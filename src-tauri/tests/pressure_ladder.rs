//! Escada de alívio, degraus 1 a 3 (AC-PG-10 a AC-PG-19, AC-PG-29, AC-PG-53): freio, freio
//! preventivo, pausa e encerramento sobre um controle falso do Windows, o diário gravado antes de
//! cada ação e desfeito depois de uma queda, notificações por episódio e a auditoria; e o controle
//! real contra um processo de verdade.
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use aioson_os_monitor_lib::history::PressureAuditKind;
use aioson_os_monitor_lib::pressure::alerts::{self, AuditTrail, Reading};
use aioson_os_monitor_lib::pressure::classify::{Classification, CpuState, MemoryState, Thresholds};
use aioson_os_monitor_lib::pressure::config::{NeverTouchItem, PressureConfig};
use aioson_os_monitor_lib::pressure::control::{ControlError, ControlErrorKind, Priority, ProcessControl, ProcessKey, WindowsControl};
use aioson_os_monitor_lib::pressure::journal::{self, ActionJournal, BrakeLevel, JOURNAL_FILE, PauseEntry};
use aioson_os_monitor_lib::pressure::ladder::{
    BrakeStepStatus, Decider, Ladder, LadderEvent, Metric, ReleaseCause, TickInput, may_pause_or_kill,
};
use aioson_os_monitor_lib::pressure::trees::{OriginKind, TreeKind, TreeMember, WorkTree};

const GB: u64 = 1 << 30;
const T0: u64 = 1_700_000_000_000;
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("aioson-os-monitor-ladder-{name}-{}-{}-{nanos}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// O Windows de mentira: prioridades e EcoQoS por processo, recusas e alvos trocados.
#[derive(Default)]
struct World {
    priority: HashMap<ProcessKey, Priority>,
    efficiency: HashMap<ProcessKey, bool>,
    denied: HashSet<u32>,
    changed: HashSet<u32>,
    calls: usize,
    /// Pasta do diário: cada mudança de prioridade confere que a entrada já está no disco.
    journal_dir: Option<PathBuf>,
    unjournaled_actions: usize,
    suspended: HashSet<ProcessKey>,
    terminated: Vec<u32>,
}

#[derive(Clone, Default)]
struct FakeControl(Arc<Mutex<World>>);

impl FakeControl {
    fn world(&self) -> std::sync::MutexGuard<'_, World> {
        self.0.lock().unwrap()
    }

    fn check(&self, key: ProcessKey) -> Result<(), ControlError> {
        let mut world = self.world();
        world.calls += 1;
        if world.terminated.contains(&key.pid) {
            return Err(ControlError::new(ControlErrorKind::Gone, "o processo já terminou"));
        }
        if world.changed.contains(&key.pid) {
            return Err(ControlError::new(ControlErrorKind::TargetChanged, "o alvo mudou: o PID agora é de outro processo"));
        }
        if world.denied.contains(&key.pid) {
            return Err(ControlError::new(
                ControlErrorKind::Denied,
                "o Windows recusou mudar a prioridade (acesso negado; seria preciso administrador, e o app não pede elevação)",
            ));
        }
        Ok(())
    }

    fn priority_of(&self, pid: u32) -> Priority {
        let world = self.world();
        world.priority.iter().find(|(k, _)| k.pid == pid).map(|(_, p)| *p).unwrap_or(Priority::Normal)
    }

    fn efficiency_of(&self, pid: u32) -> bool {
        let world = self.world();
        world.efficiency.iter().any(|(k, on)| k.pid == pid && *on)
    }

    fn is_suspended(&self, pid: u32) -> bool {
        self.world().suspended.iter().any(|k| k.pid == pid)
    }

    fn terminated(&self) -> Vec<u32> {
        self.world().terminated.clone()
    }

    /// Confere que o processo já está no diário em disco antes da ação.
    fn note_journal(&self, pid: u32) {
        let mut world = self.world();
        if let Some(dir) = world.journal_dir.clone() {
            let text = fs::read_to_string(dir.join(JOURNAL_FILE)).unwrap_or_default();
            if !text.contains(&format!("\"pid\":{pid}")) {
                world.unjournaled_actions += 1;
            }
        }
    }
}

impl ProcessControl for FakeControl {
    fn priority(&self, key: ProcessKey) -> Result<Priority, ControlError> {
        self.check(key)?;
        Ok(self.world().priority.get(&key).copied().unwrap_or(Priority::Normal))
    }

    fn set_priority(&self, key: ProcessKey, priority: Priority) -> Result<(), ControlError> {
        self.check(key)?;
        let mut world = self.world();
        if priority == Priority::BelowNormal
            && let Some(dir) = world.journal_dir.clone()
        {
            let text = fs::read_to_string(dir.join(JOURNAL_FILE)).unwrap_or_default();
            if !text.contains(&format!("\"pid\":{}", key.pid)) {
                world.unjournaled_actions += 1;
            }
        }
        world.priority.insert(key, priority);
        Ok(())
    }

    fn set_efficiency(&self, key: ProcessKey, on: bool) -> Result<(), ControlError> {
        self.check(key)?;
        self.world().efficiency.insert(key, on);
        Ok(())
    }

    fn suspend(&self, key: ProcessKey) -> Result<(), ControlError> {
        self.check(key)?;
        self.note_journal(key.pid);
        self.world().suspended.insert(key);
        Ok(())
    }

    fn resume(&self, key: ProcessKey) -> Result<(), ControlError> {
        self.check(key)?;
        self.world().suspended.remove(&key);
        Ok(())
    }

    fn terminate(&self, key: ProcessKey) -> Result<(), ControlError> {
        self.check(key)?;
        let mut world = self.world();
        world.suspended.remove(&key);
        world.terminated.push(key.pid);
        Ok(())
    }
}

fn member(pid: u32, parent: Option<u32>, name: &str) -> TreeMember {
    TreeMember {
        key: ProcessKey { pid, started_at_s: 1_700_000_000 + u64::from(pid) },
        parent_pid: parent,
        name: name.to_string(),
        exe: Some(PathBuf::from(format!(r"C:\tools\{name}"))),
        cwd: Some(PathBuf::from(r"C:\dev\aioson-play")),
        label: name.trim_end_matches(".exe").to_string(),
        cpu_pct: 0.0,
        disk_bytes: 0,
    }
}

/// Uma árvore com a raiz `root` e os filhos dados (`pid`, nome).
#[allow(clippy::too_many_arguments)]
fn tree(root: u32, label: &str, project: &str, kind: TreeKind, memory_gb: f64, cpu: f64, build: bool, kids: &[(u32, &str)]) -> WorkTree {
    let root_name = format!("{}.exe", label.split(' ').next().unwrap());
    let mut members = vec![member(root, Some(1), &root_name)];
    members.extend(kids.iter().map(|(pid, name)| member(*pid, Some(root), name)));
    WorkTree {
        id: format!("{root}-{}", 1_700_000_000 + u64::from(root)),
        root_pid: root,
        root_started_at_s: 1_700_000_000 + u64::from(root),
        kind,
        label: label.to_string(),
        project: project.to_string(),
        command: label.to_string(),
        cwd: format!(r"C:\dev\{project}"),
        processes: Vec::new(),
        process_count: members.len(),
        memory_bytes: (memory_gb * GB as f64) as u64,
        cpu_pct: cpu,
        age_secs: 60,
        growth_mb_per_min: 0.0,
        ports: Vec::new(),
        origin: Some("claude · sessão do aioson-play".to_string()),
        origin_kind: Some(OriginKind::Agent),
        guard: (kind == TreeKind::Agent).then(|| "CLI de agente".to_string()),
        stale: None,
        is_build_or_test: build,
        is_heavy: build && memory_gb >= 1.0,
        brake: None,
        never_touch: None,
        paused_until_ms: None,
        origin_agent: None,
        origin_cli: None,
        members,
    }
}

fn cargo() -> WorkTree {
    tree(100, "cargo build", "aioson-play", TreeKind::Work, 6.8, 30.0, true, &[(101, "rustc.exe"), (102, "rustc.exe")])
}

fn playwright() -> WorkTree {
    tree(200, "playwright test", "aioson-os-monitor", TreeKind::Work, 3.1, 70.0, true, &[(201, "chrome.exe")])
}

fn dev_server() -> WorkTree {
    tree(300, "node vite", "site", TreeKind::Work, 0.4, 1.0, false, &[])
}

fn agent() -> WorkTree {
    tree(400, "claude", "aioson-play", TreeKind::Agent, 9.0, 5.0, false, &[])
}

fn classification(memory: MemoryState, cpu: CpuState, episode: Option<u64>) -> Classification {
    Classification { memory, cpu, cpu_high_since_ms: None, episode_started_at_ms: episode }
}

fn critical(episode: u64) -> Option<Classification> {
    Some(classification(MemoryState::Critical, CpuState::Normal, Some(episode)))
}

fn calm() -> Option<Classification> {
    Some(classification(MemoryState::Normal, CpuState::Normal, None))
}

struct Harness {
    fake: FakeControl,
    ladder: Ladder,
    dir: PathBuf,
    config: PressureConfig,
    away: bool,
}

impl Harness {
    fn new(name: &str) -> Self {
        let dir = temp_dir(name);
        let fake = FakeControl::default();
        fake.world().journal_dir = Some(dir.clone());
        let journal = Arc::new(Mutex::new(ActionJournal::new(&dir)));
        let ladder = Ladder::new(Box::new(fake.clone()), journal, Arc::new(AtomicBool::new(false)));
        Self { fake, ladder, dir, config: PressureConfig::default(), away: false }
    }

    fn tick(&mut self, now: u64, classification: Option<Classification>, trees: &mut [WorkTree]) -> Vec<LadderEvent> {
        let input = TickInput { now_ms: now, classification, processes_ok: true, config: &self.config, away_mode: self.away };
        self.ladder.tick(&input, trees)
    }

    fn journal_lines(&self) -> usize {
        journal::read_entries(&self.dir.join(JOURNAL_FILE)).len()
    }
}

fn braked_tree(events: &[LadderEvent]) -> Option<(String, Decider, Option<Metric>, Option<f64>)> {
    events.iter().find_map(|e| match e {
        LadderEvent::Braked { tree, decided_by, metric, threshold_pct } => Some((tree.label.clone(), *decided_by, *metric, *threshold_pct)),
        _ => None,
    })
}

#[test]
fn ac_pg_11_episode_start_brakes_the_heaviest_work_tree_with_efficiency_mode() {
    let mut h = Harness::new("ac11");
    h.config.preventive_brake = false;
    let mut trees = vec![cargo(), playwright(), agent()];
    let events = h.tick(T0, critical(T0), &mut trees);

    assert!(events.contains(&LadderEvent::EpisodeStarted { at_ms: T0 }));
    let (label, decided_by, metric, threshold) = braked_tree(&events).expect("step 1 acted");
    assert_eq!(label, "cargo build", "the work tree with most memory, never the agent CLI");
    assert_eq!((decided_by, metric, threshold), (Decider::Rule, Some(Metric::Memory), Some(90.0)));
    for pid in [100, 101, 102] {
        assert_eq!(h.fake.priority_of(pid), Priority::BelowNormal);
        assert!(h.fake.efficiency_of(pid), "pid {pid} has Efficiency mode");
    }
    assert_eq!(h.fake.priority_of(200), Priority::Normal);
    assert_eq!(h.fake.priority_of(400), Priority::Normal);
    assert_eq!(trees[0].brake, Some(BrakeLevel::Brake));
    assert_eq!(h.ladder.view().brake.status, BrakeStepStatus::Applied);
    assert_eq!(h.fake.world().unjournaled_actions, 0, "every action was in the journal on disk first");
    assert_eq!(h.journal_lines(), 3);

    // A leitura seguinte, ainda no crítico, não age de novo nem notifica.
    let again = h.tick(T0 + 2_000, critical(T0), &mut trees);
    assert!(braked_tree(&again).is_none());
}

#[test]
fn ac_pg_11_saturated_cpu_brakes_the_tree_using_most_cpu() {
    let mut h = Harness::new("ac11cpu");
    let mut trees = vec![cargo(), playwright()];
    let cpu = Some(classification(MemoryState::Normal, CpuState::Saturated, Some(T0)));
    let events = h.tick(T0, cpu, &mut trees);
    let (label, _, metric, threshold) = braked_tree(&events).unwrap();
    assert_eq!((label.as_str(), metric, threshold), ("playwright test", Some(Metric::Cpu), Some(90.0)));
}

#[test]
fn ac_pg_11_brake_leaves_when_the_episode_ends_and_builds_return_to_the_preventive_level() {
    let mut h = Harness::new("ac11end");
    let mut trees = vec![cargo(), dev_server()];
    h.tick(T0, critical(T0), &mut trees);
    assert!(h.fake.efficiency_of(100));

    // 60 s fora da pressão: o classificador fecha o episódio.
    let events = h.tick(T0 + 70_000, calm(), &mut trees);
    assert!(events.iter().any(|e| matches!(e, LadderEvent::Released { cause: ReleaseCause::PressureGone, decided_by: Decider::Rule, .. })));
    assert!(events.iter().any(|e| matches!(e, LadderEvent::EpisodeEnded { rule_acted: true, .. })));
    assert!(!h.fake.efficiency_of(100), "Efficiency mode returned to Windows");
    assert_eq!(h.fake.priority_of(100), Priority::BelowNormal, "a compiler goes back to the preventive brake");
    assert_eq!(trees[0].brake, Some(BrakeLevel::Preventive));
    assert_eq!(h.ladder.view().brake.status, BrakeStepStatus::Idle);
}

#[test]
fn ac_pg_11_a_braked_non_build_tree_returns_to_its_normal_priority() {
    let mut h = Harness::new("ac11dev");
    let mut big_server = dev_server();
    big_server.memory_bytes = 8 * GB;
    let mut trees = vec![big_server];
    h.tick(T0, critical(T0), &mut trees);
    assert_eq!(h.fake.priority_of(300), Priority::BelowNormal);
    h.tick(T0 + 70_000, calm(), &mut trees);
    assert_eq!(h.fake.priority_of(300), Priority::Normal);
    assert_eq!(h.journal_lines(), 0, "nothing left in the journal");
}

#[test]
fn ac_pg_10_preventive_brake_lowers_builds_without_efficiency_and_switching_it_off_restores_them() {
    let mut h = Harness::new("ac10");
    let mut trees = vec![cargo(), dev_server(), agent()];
    let events = h.tick(T0, calm(), &mut trees);
    assert!(events.iter().any(|e| matches!(e, LadderEvent::Preventive { on: true, .. })));
    for pid in [100, 101, 102] {
        assert_eq!(h.fake.priority_of(pid), Priority::BelowNormal);
        assert!(!h.fake.efficiency_of(pid));
    }
    assert_eq!(h.fake.priority_of(300), Priority::Normal, "a dev server is not a build");
    assert_eq!(h.fake.priority_of(400), Priority::Normal);

    // Um rustc novo entra na árvore e é freado na leitura seguinte (até 2 leituras).
    trees[0].members.push(member(103, Some(100), "rustc.exe"));
    h.tick(T0 + 2_000, calm(), &mut trees);
    assert_eq!(h.fake.priority_of(103), Priority::BelowNormal);

    h.config.preventive_brake = false;
    let events = h.tick(T0 + 4_000, calm(), &mut trees);
    assert!(events.iter().any(|e| matches!(e, LadderEvent::Preventive { on: false, .. })));
    for pid in [100, 101, 102, 103] {
        assert_eq!(h.fake.priority_of(pid), Priority::Normal, "pid {pid} back to normal");
    }
    assert!(!h.ladder.view().preventive_on);
}

#[test]
fn ac_pg_12_undo_releases_the_brake_and_the_ladder_does_not_brake_again_in_the_episode() {
    let mut h = Harness::new("ac12");
    let mut trees = vec![cargo(), playwright()];
    h.tick(T0, critical(T0), &mut trees);
    let id = trees[0].id.clone();

    let events = h.ladder.release(&id, T0 + 3_000, &h.config.clone()).unwrap();
    assert!(events.iter().any(|e| matches!(e, LadderEvent::Released { decided_by: Decider::Owner, cause: ReleaseCause::Undo, .. })));
    assert!(!h.fake.efficiency_of(100));
    assert_eq!(h.fake.priority_of(100), Priority::BelowNormal, "undo returns a compiler to the preventive brake");
    let view = h.ladder.view();
    assert_eq!(view.brake.status, BrakeStepStatus::Undone, "shows 'desfeito por você'");
    assert_eq!(view.brake.at_ms, Some(T0 + 3_000));

    // Ainda no episódio: nenhuma árvore é freada de novo sozinha.
    let events = h.tick(T0 + 4_000, critical(T0), &mut trees);
    assert!(braked_tree(&events).is_none());
    assert!(!h.fake.efficiency_of(100) && !h.fake.efficiency_of(200));

    // "Frear de novo" é do dono.
    let events = h.ladder.brake(&id, T0 + 5_000, &h.config.clone()).unwrap();
    assert_eq!(braked_tree(&events).map(|b| b.1), Some(Decider::Owner));
    assert!(h.fake.efficiency_of(100));
    assert_eq!(h.ladder.view().brake.status, BrakeStepStatus::Applied);

    // "Soltar freio" de novo; uma árvore sem freio responde que o freio já saiu.
    h.ladder.release(&id, T0 + 6_000, &h.config.clone()).unwrap();
    assert_eq!(h.ladder.release(&id, T0 + 7_000, &h.config.clone()).unwrap_err(), "O freio já saiu.");
}

#[test]
fn ac_pg_12_the_owner_can_brake_any_tree_outside_an_episode() {
    let mut h = Harness::new("ac12manual");
    let mut trees = vec![dev_server(), agent()];
    h.tick(T0, calm(), &mut trees);
    // AC-PG-15: o freio vale até numa árvore protegida.
    h.ladder.brake(&trees[1].id, T0 + 1_000, &h.config.clone()).unwrap();
    assert_eq!(h.fake.priority_of(400), Priority::BelowNormal);
    assert!(h.fake.efficiency_of(400));
    assert_eq!(h.ladder.brake("9-9", T0, &h.config.clone()).unwrap_err(), "Essa árvore não existe mais.");
}

#[test]
fn ac_pg_17_a_crash_with_brakes_applied_is_undone_on_the_next_start() {
    let mut h = Harness::new("ac17");
    let mut trees = vec![cargo(), dev_server()];
    h.tick(T0, critical(T0), &mut trees);
    assert_eq!(h.journal_lines(), 3);
    // O app morre aqui: o diário continua no disco. Outra abertura desfaz tudo.
    drop(h.ladder);
    let restored = journal::recover(&h.fake, &h.dir).restored;
    assert_eq!(restored.len(), 3);
    assert!(restored.iter().all(|r| r.error.is_none()));
    for pid in [100, 101, 102] {
        assert_eq!(h.fake.priority_of(pid), Priority::Normal);
        assert!(!h.fake.efficiency_of(pid));
    }
    assert!(!h.dir.join(JOURNAL_FILE).exists(), "the journal is empty after recovery");
}

#[test]
fn ac_pg_17_a_normal_exit_undoes_everything_and_stops_the_ladder() {
    let dir = temp_dir("ac17exit");
    let fake = FakeControl::default();
    let journal = Arc::new(Mutex::new(ActionJournal::new(&dir)));
    let halted = Arc::new(AtomicBool::new(false));
    let mut ladder = Ladder::new(Box::new(fake.clone()), Arc::clone(&journal), Arc::clone(&halted));
    let config = PressureConfig::default();
    let mut trees = vec![cargo()];
    ladder.tick(&TickInput { now_ms: T0, classification: critical(T0), processes_ok: true, config: &config, away_mode: false }, &mut trees);

    // RunEvent::Exit: sob o lock do diário, para a escada e desfaz tudo.
    {
        let mut journal = journal.lock().unwrap();
        halted.store(true, Ordering::SeqCst);
        journal::undo_all(&fake, &mut journal);
    }
    assert_eq!(fake.priority_of(100), Priority::Normal);
    ladder.tick(&TickInput { now_ms: T0 + 2_000, classification: critical(T0), processes_ok: true, config: &config, away_mode: false }, &mut trees);
    assert_eq!(fake.priority_of(100), Priority::Normal, "nothing new after the exit");
    assert!(!dir.join(JOURNAL_FILE).exists());
}

#[test]
fn ac_pg_17_a_child_born_under_the_brake_goes_back_to_normal_not_to_its_inherited_priority() {
    let mut h = Harness::new("ac17child");
    let mut trees = vec![cargo()];
    h.config.preventive_brake = false;
    h.tick(T0, critical(T0), &mut trees);
    // O cargo freado cria um rustc, que já nasce abaixo do normal (herança do Windows).
    let child = member(105, Some(100), "rustc.exe");
    h.fake.world().priority.insert(child.key, Priority::BelowNormal);
    trees[0].members.push(child);
    h.tick(T0 + 2_000, critical(T0), &mut trees);
    h.tick(T0 + 70_000, calm(), &mut trees);
    assert_eq!(h.fake.priority_of(105), Priority::Normal);
}

#[test]
fn ac_pg_17_an_owner_low_priority_is_kept_when_the_brake_leaves() {
    let mut h = Harness::new("ac17own");
    h.config.preventive_brake = false;
    let mut trees = vec![cargo()];
    h.fake.world().priority.insert(trees[0].members[0].key, Priority::Idle);
    h.tick(T0, critical(T0), &mut trees);
    h.tick(T0 + 70_000, calm(), &mut trees);
    assert_eq!(h.fake.priority_of(100), Priority::Idle);
}

#[test]
fn ac_pg_19_a_refused_brake_shows_the_reason_and_is_tried_at_most_once_more() {
    let mut h = Harness::new("ac19");
    h.config.preventive_brake = false;
    h.fake.world().denied.insert(100);
    let mut trees = vec![cargo(), playwright()];

    let first = h.tick(T0, critical(T0), &mut trees);
    assert!(first.iter().any(|e| matches!(e, LadderEvent::BrakeRefused { attempt: 1, .. })));
    assert!(braked_tree(&first).is_none());
    let second = h.tick(T0 + 2_000, critical(T0), &mut trees);
    assert!(second.iter().any(|e| matches!(e, LadderEvent::BrakeRefused { attempt: 2, .. })));
    let calls_after_two = h.fake.world().calls;

    // As tentativas acabaram: a escada segue com o próximo trabalho e mostra o motivo.
    let third = h.tick(T0 + 4_000, critical(T0), &mut trees);
    assert_eq!(braked_tree(&third).map(|b| b.0), Some("playwright test".to_string()));
    assert!(h.fake.efficiency_of(200));
    assert!(h.fake.world().calls > calls_after_two);
    assert_eq!(h.fake.priority_of(100), Priority::Normal);
    assert_eq!(h.journal_lines(), 2, "the refused tree left nothing in the journal");

    // Sem outro alvo, a escada mostra a recusa com o motivo.
    let mut h = Harness::new("ac19only");
    h.config.preventive_brake = false;
    h.fake.world().denied.insert(100);
    let mut only = vec![cargo()];
    for n in 0..4 {
        h.tick(T0 + n * 2_000, critical(T0), &mut only);
    }
    let view = h.ladder.view();
    assert_eq!(view.brake.status, BrakeStepStatus::Refused);
    // AC-PG-53: a recusa diz que seria preciso administrador e que o app não pede elevação.
    assert!(view.brake.reason.unwrap().contains("o app não pede elevação"));
}

#[test]
fn rule_13_a_reused_pid_is_never_touched_and_does_not_count_as_a_refusal() {
    let mut h = Harness::new("rule13");
    h.config.preventive_brake = false;
    h.fake.world().changed.insert(100);
    let mut trees = vec![cargo()];
    let events = h.tick(T0, critical(T0), &mut trees);
    assert!(!events.iter().any(|e| matches!(e, LadderEvent::BrakeRefused { .. })));
    assert!(!h.fake.world().priority.keys().any(|k| k.pid == 100));
    assert!(journal::read_entries(&h.dir.join(JOURNAL_FILE)).iter().all(|e| e.key.pid != 100));
}

#[test]
fn rule_13_a_failed_process_reading_takes_no_new_action() {
    let mut h = Harness::new("rule13read");
    let mut trees = vec![cargo()];
    let input = TickInput { now_ms: T0, classification: critical(T0), processes_ok: false, config: &h.config, away_mode: false };
    let events = h.ladder.tick(&input, &mut trees);
    assert!(braked_tree(&events).is_none());
    assert_eq!(h.fake.world().calls, 0);
    assert_eq!(
        h.ladder.brake(&trees[0].id, T0, &PressureConfig::default()).unwrap_err(),
        "Sem leitura boa da memória e dos processos agora. Tente de novo em instantes."
    );
}

#[test]
fn ac_pg_15_guarded_and_never_touch_trees_cannot_be_paused_or_killed_but_can_be_braked() {
    let mut config = PressureConfig::default();
    assert_eq!(may_pause_or_kill(&cargo(), &config), Ok(()));
    let guarded = may_pause_or_kill(&agent(), &config).unwrap_err();
    assert!(guarded.contains("CLI de agente") && guarded.contains("Só o freio é permitido."));

    // O item do dono casa com um processo no fundo da árvore: a árvore inteira fica protegida.
    config.never_touch.push(NeverTouchItem { exe: Some("chrome.exe".to_string()), folder: None });
    let message = may_pause_or_kill(&playwright(), &config).unwrap_err();
    assert_eq!(message, "\"chrome.exe\" está na sua lista \"nunca tocar\". Só o freio é permitido.");
    // Pasta pelo cwd, e o par pelos dois.
    config.never_touch = vec![NeverTouchItem { exe: None, folder: Some(r"C:\dev\aioson-play".to_string()) }];
    assert!(may_pause_or_kill(&cargo(), &config).is_err());
    config.never_touch = vec![NeverTouchItem { exe: Some("node.exe".to_string()), folder: Some(r"C:\dev\aioson-play".to_string()) }];
    assert_eq!(may_pause_or_kill(&cargo(), &config), Ok(()));

    // A tela mostra a marca na árvore cuja raiz está na lista; o freio continua valendo.
    let mut h = Harness::new("ac15");
    h.config.never_touch = vec![NeverTouchItem { exe: Some("cargo.exe".to_string()), folder: None }];
    let mut trees = vec![cargo()];
    h.tick(T0, critical(T0), &mut trees);
    assert_eq!(trees[0].never_touch.as_deref(), Some("cargo.exe"));
    assert!(h.fake.efficiency_of(100));
}

#[test]
fn ac_pg_18_each_action_is_audited_with_metric_threshold_mode_decider_and_before_and_after() {
    let mut h = Harness::new("ac18");
    let mut trees = vec![cargo(), playwright()];
    let events = h.tick(T0, critical(T0), &mut trees);
    let mut trail = AuditTrail::default();
    trail.collect(&events, Reading { memory_pct: Some(91.2), cpu_pct: Some(64.0) }, false);
    let records = trail.finish(Reading { memory_pct: Some(88.5), cpu_pct: Some(40.0) });
    let brake = records.iter().find(|r| r.action == PressureAuditKind::Brake).expect("brake audited");
    assert_eq!((brake.tree.as_str(), brake.project.as_str()), ("cargo build", "aioson-play"));
    assert_eq!((brake.metric.as_deref(), brake.threshold_pct), (Some("memory"), Some(90.0)));
    assert_eq!((brake.mode.as_str(), brake.decided_by.as_str()), ("present", "rule"));
    assert_eq!((brake.memory_before_pct, brake.cpu_before_pct), (Some(91.2), Some(64.0)));
    assert_eq!((brake.memory_after_pct, brake.cpu_after_pct), (Some(88.5), Some(40.0)));
    let preventive = records.iter().find(|r| r.action == PressureAuditKind::PreventiveOn).expect("the preventive brake is audited too");
    assert_eq!(preventive.tree, "playwright test");

    let undo = h.ladder.release(&trees[0].id, T0 + 1_000, &h.config.clone()).unwrap();
    trail.collect(&undo, Reading::default(), false);
    let records = trail.finish(Reading::default());
    let release = records.iter().find(|r| r.action == PressureAuditKind::Release).unwrap();
    assert_eq!((release.decided_by.as_str(), release.reason.as_deref()), ("owner", Some("desfeito pelo dono")));
}

#[test]
fn ac_pg_29_notifications_come_only_at_episode_start_and_at_the_end_after_an_action() {
    let mut h = Harness::new("ac29");
    let thresholds = Thresholds::default();
    let mut trees = vec![cargo(), agent()];
    let reading = Reading { memory_pct: Some(91.4), cpu_pct: Some(55.0) };

    let start = h.tick(T0, critical(T0), &mut trees);
    let notices = alerts::notices(&start, critical(T0).as_ref(), reading, &thresholds, &trees);
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].title, "Memória em 91%");
    assert_eq!(notices[0].body, "Freei cargo build em aioson-play: prioridade abaixo do normal e Efficiency mode. Nada se perde.");
    assert_eq!(notices[0].undo_tree.as_deref(), Some(trees[0].id.as_str()), "a reversible action offers 'Desfazer'");

    // Nenhuma notificação por leitura.
    for n in 1..5 {
        let events = h.tick(T0 + n * 2_000, critical(T0), &mut trees);
        assert!(alerts::notices(&events, critical(T0).as_ref(), reading, &thresholds, &trees).is_empty());
    }

    let end = h.tick(T0 + 80_000, calm(), &mut trees);
    let after = Reading { memory_pct: Some(72.0), cpu_pct: Some(20.0) };
    let notices = alerts::notices(&end, calm().as_ref(), after, &thresholds, &trees);
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].title, "Pressão aliviada");
    assert_eq!(notices[0].body, "Memória em 72% e CPU em 20%. O freio saiu de cargo build em aioson-play.");
    assert!(notices[0].undo_tree.is_none());
}

#[test]
fn ac_pg_29_an_episode_without_action_names_the_heaviest_tree_and_ends_silently() {
    let mut h = Harness::new("ac29none");
    let thresholds = Thresholds::default();
    let mut trees = vec![agent()];
    let start = h.tick(T0, critical(T0), &mut trees);
    let notices = alerts::notices(&start, critical(T0).as_ref(), Reading { memory_pct: Some(93.0), cpu_pct: None }, &thresholds, &trees);
    assert_eq!(notices[0].body, "O que mais pesa no Play: claude em aioson-play (9,0 GB). Nenhum trabalho para frear agora.");
    assert!(notices[0].undo_tree.is_none());
    let end = h.tick(T0 + 80_000, calm(), &mut trees);
    assert!(alerts::notices(&end, calm().as_ref(), Reading::default(), &thresholds, &trees).is_empty());

    // Uma recusa não oferece "Desfazer".
    let mut h = Harness::new("ac29refused");
    h.fake.world().denied.insert(100);
    let mut trees = vec![cargo()];
    let start = h.tick(T0, critical(T0), &mut trees);
    let notices = alerts::notices(&start, critical(T0).as_ref(), Reading { memory_pct: Some(91.0), cpu_pct: None }, &thresholds, &trees);
    assert!(notices[0].body.starts_with("Não deu para frear cargo build em aioson-play: o Windows recusou"));
    assert!(notices[0].undo_tree.is_none());
}

/// Horário de criação de um processo real, como o `sysinfo` dá ao app.
fn started_at_s(pid: u32) -> u64 {
    let mut system = sysinfo::System::new().unwrap();
    let pid = sysinfo::Pid::from_u32(pid);
    system.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
    system.process(pid).expect("process is alive").start_time()
}

#[test]
#[cfg(windows)]
fn ac_pg_11_windows_control_brakes_a_real_process_and_checks_its_creation_time() {
    use std::os::windows::process::CommandExt;

    const NORMAL_PRIORITY_CLASS: u32 = 0x20;
    let mut child = std::process::Command::new("ping")
        .args(["-n", "30", "127.0.0.1"])
        .creation_flags(NORMAL_PRIORITY_CLASS)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let key = ProcessKey { pid: child.id(), started_at_s: started_at_s(child.id()) };
    let control = WindowsControl;
    assert_eq!(control.priority(key), Ok(Priority::Normal));
    control.set_priority(key, Priority::BelowNormal).unwrap();
    control.set_efficiency(key, true).unwrap();
    assert_eq!(control.priority(key), Ok(Priority::BelowNormal));

    // RULE-13: com outro horário de criação, o PID é de outro processo e nada acontece.
    let reused = ProcessKey { pid: key.pid, started_at_s: key.started_at_s - 120 };
    let err = control.set_priority(reused, Priority::Normal).unwrap_err();
    assert_eq!(err.kind, ControlErrorKind::TargetChanged);
    assert_eq!(control.priority(key), Ok(Priority::BelowNormal));

    control.set_efficiency(key, false).unwrap();
    control.set_priority(key, Priority::Normal).unwrap();
    assert_eq!(control.priority(key), Ok(Priority::Normal));
    child.kill().unwrap();
    let _ = child.wait();
    assert_eq!(control.priority(key).unwrap_err().kind, ControlErrorKind::Gone);
}

#[test]
fn ac_pg_53_a_protected_system_process_is_refused_with_the_reason_and_no_elevation_prompt() {
    // O processo System (PID 4) recusa PROCESS_SET_INFORMATION até para administrador; com o
    // horário de criação 0, mesmo uma abertura aceita seria "alvo mudou" e nada mudaria.
    let err = WindowsControl.set_priority(ProcessKey { pid: 4, started_at_s: 0 }, Priority::BelowNormal).unwrap_err();
    assert_ne!(err.kind, ControlErrorKind::Gone);
    if err.kind == ControlErrorKind::Denied {
        assert!(err.reason.contains("seria preciso administrador, e o app não pede elevação"), "{}", err.reason);
    }
}

#[test]
fn journal_rewrites_only_what_is_applied_and_removes_the_file_when_empty() {
    let dir = temp_dir("journal");
    let mut journal = ActionJournal::new(&dir);
    let key = ProcessKey { pid: 7, started_at_s: 70 };
    journal
        .record(journal::JournalEntry { key, original: Priority::Normal, level: BrakeLevel::Preventive, at_ms: 1 })
        .unwrap();
    journal.record(journal::JournalEntry { key, original: Priority::Normal, level: BrakeLevel::Brake, at_ms: 2 }).unwrap();
    let entries = journal::read_entries(&dir.join(JOURNAL_FILE));
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].level, BrakeLevel::Brake);
    journal.forget(&key).unwrap();
    assert!(!dir.join(JOURNAL_FILE).exists());
    assert!(!Path::new(&dir.join("pressure-actions.jsonl.tmp")).exists());
}

// AC-SR-01 AC-SR-03 AC-SR-05 AC-SR-31
#[test]
fn early_brake_preserves_undo_and_protection_without_starting_critical_policy() {
    use aioson_os_monitor_lib::pressure::recovery::Recovery;
    let mut h = Harness::new("early");
    h.config.preventive_brake = false;
    h.config.extra_relief = Some(true);
    h.config.never_touch.push(NeverTouchItem { exe: Some("rustc.exe".into()), folder: None });
    let mut recovery = Recovery::default();
    let mut view = pressure_view(82.0, MemoryState::Attention, CpuState::Normal);
    view.trees = vec![cargo(), playwright(), agent()];
    view.process_bytes = Some(32 * GB);
    for time in (0..=30_000).step_by(2000) {
        view.read_at_ms = T0 + time;
        if time == 30_000 {
            let sample = view.sample.as_mut().unwrap();
            sample.memory_pct = 83.0;
            sample.physical_pct = 79.0;
            sample.commit_pct = 83.0;
        }
        let input = TickInput { now_ms: T0 + time, config: &h.config, processes_ok: true,
            classification: Some(classification(MemoryState::Attention, CpuState::Normal, None)), away_mode: false };
        recovery.prepare(time, &view, &input, &mut h.ladder);
        let mut events = h.ladder.tick(&input, &mut view.trees);
        recovery.finish(time, &mut view, &h.config, &h.ladder, &mut events, || None);
        assert_eq!(braked_tree(&events).is_some(), time == 30_000);
        assert!(!h.ladder.has_brake());
        assert!(!h.ladder.is_exhausted(false));
        assert_eq!(h.ladder.step1_at_ms(), None);
    }
    assert_eq!(h.fake.priority_of(100), Priority::Normal);
    assert_eq!(h.fake.priority_of(200), Priority::BelowNormal);
    let id = view.trees[1].id.clone();
    h.ladder.release(&id, T0 + 31_000, &h.config).unwrap();
    h.tick(T0 + 32_000, critical(T0 + 32_000), &mut view.trees);
    assert_eq!(h.fake.priority_of(200), Priority::Normal);
    assert_eq!(h.ladder.early_undo(), Some(id.as_str()));
}

// AC-SR-02 AC-SR-03 AC-SR-05 AC-SR-06 AC-SR-07 AC-SR-31
#[test]
fn recovery_observes_one_attempt_across_emergency_and_requires_sixty_normal_seconds() {
    use aioson_os_monitor_lib::pressure::recovery::Recovery;
    let mut h = Harness::new("recovery");
    let mut recovery = Recovery::default();
    let mut read = |at, state, processes_ok| {
        let pct = match state {
            MemoryState::Emergency => 97.0,
            MemoryState::Normal => 68.0,
            _ => 90.0,
        };
        let mut view = pressure_view(pct, state, CpuState::Normal);
        view.read_at_ms = T0 + at;
        if processes_ok {
            view.trees = (0..7).map(|n| tree(200+n, "node server", "local", TreeKind::Work, 1.0, 0.0, false, &[])).collect();
            view.trees.push(agent());
            view.process_bytes = Some(20 * GB);
        } else {
            view.processes_error = Some("missing".into());
        }
        let episode = (state != MemoryState::Normal).then_some(T0);
        let input = TickInput { now_ms: T0 + at, config: &h.config, processes_ok,
            classification: Some(classification(state, CpuState::Normal, episode)), away_mode: false };
        recovery.prepare(at, &view, &input, &mut h.ladder);
        let mut events = h.ladder.tick(&input, &mut view.trees);
        recovery.finish(at, &mut view, &h.config, &h.ladder, &mut events, || None);
        view.recovery.episode.unwrap()
    };
    let start = read(0,MemoryState::Critical,true);
    assert!(start.attempts.is_empty() && start.early_target.is_none());
    let groups = start.trigger.groups.unwrap();
    assert_eq!((groups.eligible,groups.protected,groups.outside),(7*GB,9*GB,4*GB));
    let next = read(2000, MemoryState::Critical, true);
    assert_eq!(next.attempts[0].action, "unsupported");
    let partial = read(4000, MemoryState::Emergency, false);
    assert_eq!(partial.status, "emergency");
    assert_eq!(partial.attempts[0].first.as_ref().unwrap().groups, None);
    for at in (6000..=64000).step_by(2000) {
        let e = read(at,MemoryState::Normal,true);
        assert!(e.ended_at_ms.is_none());
    }
    let resumed = read(66000, MemoryState::Critical, true);
    assert_eq!(resumed.trigger.at_ms,T0);
    assert_eq!(resumed.attempts.len(),1);
    assert_eq!(resumed.attempts[0].after.as_ref().unwrap().at_ms,T0+62000);
    for at in (68000..128000).step_by(2000) {
        assert!(read(at,MemoryState::Normal,true).ended_at_ms.is_none());
    }
    assert_eq!(read(128000,MemoryState::Normal,true).ended_at_ms,Some(T0+128000));
    let fresh = read(130000, MemoryState::Critical,true);
    assert!(fresh.attempts.is_empty());
    assert_eq!(fresh.trigger.at_ms,T0+130000);
}

// AC-SR-02 AC-SR-03
#[test]
fn cache_offer_requires_same_idle_root_and_no_protection() {
    use aioson_os_monitor_lib::pressure::cooperative::candidate;
    let mut job = tree(100,"python job","preview",TreeKind::Work,1.0,0.0,false,&[]);
    let mut config = PressureConfig::default();
    assert_eq!(candidate(&job,&config), Some(job.members[0].key));
    job.members[0].key.started_at_s += 1;
    assert!(candidate(&job,&config).is_none());
    job.members[0].key.started_at_s -= 1;
    job.members[0].disk_bytes = 65536;
    assert!(candidate(&job,&config).is_none());
    job.members[0].disk_bytes = 0;
    config.never_touch.push(NeverTouchItem { exe: Some("python.exe".into()), folder: None });
    assert!(candidate(&job,&config).is_none());
}

fn pressure_view(memory_pct: f64, memory: MemoryState, cpu: CpuState) -> aioson_os_monitor_lib::pressure::service::PressureView {
    use aioson_os_monitor_lib::pressure::ladder::LadderView;
    use aioson_os_monitor_lib::pressure::service::{PressureView, SampleView};
    PressureView {
        read_at_ms: T0,
        sample: Some(SampleView {
            memory_pct,
            physical_pct: memory_pct,
            commit_pct: 50.0,
            used_phys_bytes: 0,
            total_phys_bytes: 32 * GB,
            commit_used_bytes: 0,
            commit_limit_bytes: 50 * GB,
            cpu_pct: Some(40.0),
        }),
        sample_error: None,
        memory_state: Some(memory),
        cpu_state: Some(cpu),
        cpu_high_since_ms: None,
        episode_started_at_ms: None,
        play_open: true,
        trees: Vec::new(),
        outside: Vec::new(),
        processes_error: None,
        thresholds: Thresholds::default(),
        braked_count: 0,
        away_mode: false,
        away: None,
        ladder: LadderView::default(),
        emergency: Default::default(),
        notices: Vec::new(),
        advisor: Default::default(),
        auto_clean: Default::default(),
        recovery: Default::default(),
        process_bytes: None,
    }
}

#[test]
fn ac_pg_30_the_tray_shows_the_worst_state_between_disk_and_pressure() {
    use aioson_os_monitor_lib::monitor::DiskStatus;
    use aioson_os_monitor_lib::monitor::crossing::DiskState;
    use aioson_os_monitor_lib::monitor::tray::{combined_tooltip, worst_state};
    let disk = |state| -> Result<DiskStatus, String> {
        Ok(DiskStatus {
            drive: "C:".to_string(),
            free_bytes: 42 * GB + GB / 10,
            total_bytes: 500 * GB,
            state,
            read_at_ms: T0,
            warning_gb: 15.0,
            critical_gb: 5.0,
            interval_secs: 60,
        })
    };
    let calm = pressure_view(62.0, MemoryState::Normal, CpuState::Normal);
    let critical = pressure_view(91.4, MemoryState::Critical, CpuState::Normal);
    let cpu = pressure_view(70.0, MemoryState::Normal, CpuState::Saturated);
    let attention = pressure_view(82.0, MemoryState::Attention, CpuState::Normal);

    assert_eq!(worst_state(&disk(DiskState::Healthy), Some(&calm)), DiskState::Healthy);
    assert_eq!(worst_state(&disk(DiskState::Healthy), Some(&critical)), DiskState::Critical);
    assert_eq!(worst_state(&disk(DiskState::Healthy), Some(&cpu)), DiskState::Critical);
    assert_eq!(worst_state(&disk(DiskState::Healthy), Some(&attention)), DiskState::Warning);
    assert_eq!(worst_state(&disk(DiskState::Critical), Some(&attention)), DiskState::Critical);
    assert_eq!(worst_state(&Err("sem leitura".to_string()), Some(&critical)), DiskState::Critical);
    assert_eq!(worst_state(&disk(DiskState::Warning), None), DiskState::Warning);

    assert_eq!(
        combined_tooltip(&disk(DiskState::Healthy), Some(&critical)),
        "Aioson OS Monitor · C: 42,1 GB livres · saudável · memória 91% (crítico) · CPU 40%"
    );
    assert_eq!(combined_tooltip(&disk(DiskState::Healthy), Some(&cpu)), "Aioson OS Monitor · C: 42,1 GB livres · saudável · memória 70% · CPU 40% (saturada)");
    assert_eq!(combined_tooltip(&disk(DiskState::Healthy), None), "Aioson OS Monitor · C: 42,1 GB livres · saudável");
}

// ---------- Fase 3: degrau 2 (pausa), degrau 3 (órfãos, esquecidos e duplicados) e detalhe ----------

use aioson_os_monitor_lib::pressure::relief::{AUTO_PAUSE_WHEN_AWAY, ResumeCause, pause_needs_confirmation};
use aioson_os_monitor_lib::pressure::trees::{StaleKind, StaleMark};

/// Dois trabalhos pesados: o cargo (mais antigo, pid 100) e o playwright (mais novo, pid 200).
fn two_heavy() -> Vec<WorkTree> {
    vec![cargo(), playwright()]
}

fn forgotten_vite() -> WorkTree {
    let mut vite = tree(500, "vite", "site", TreeKind::Work, 0.9, 0.0, false, &[(501, "esbuild.exe")]);
    vite.origin = Some("terminal do Play já fechado".to_string());
    vite.origin_kind = Some(OriginKind::ClosedTerminal);
    vite.stale = Some(StaleMark { kind: StaleKind::Forgotten, reason: "esquecido: porta 5173 aberta, sem terminal do Play há 46 min".to_string() });
    vite
}

fn attention(episode: u64) -> Option<Classification> {
    Some(classification(MemoryState::Attention, CpuState::Saturated, Some(episode)))
}

#[test]
fn ac_pg_13_under_pressure_with_two_heavy_trees_the_ladder_proposes_pausing_the_newest_and_does_nothing_alone() {
    let mut h = Harness::new("ac13prop");
    let mut trees = two_heavy();
    h.tick(T0, calm(), &mut trees);
    assert!(h.ladder.view().pause.proposal.is_none(), "no pressure, nothing to pause");

    h.tick(T0 + 2_000, critical(T0 + 2_000), &mut trees);
    let proposal = h.ladder.view().pause.proposal.expect("step 2 proposes");
    assert_eq!(proposal.tree.label, "playwright test", "the newest heavy tree");
    assert_eq!(proposal.other.map(|o| o.label).as_deref(), Some("cargo build"));
    assert!(proposal.resume_on_memory);
    // Cancelar = nenhum comando: a proposta sozinha nunca suspende nada.
    h.tick(T0 + 4_000, critical(T0 + 2_000), &mut trees);
    assert!(!h.fake.is_suspended(200));
    assert!(!h.fake.is_suspended(100));

    // Com um só trabalho pesado, pausar não ajudaria.
    let mut one = vec![cargo()];
    h.tick(T0 + 6_000, critical(T0 + 2_000), &mut one);
    assert!(h.ladder.view().pause.proposal.is_none());
}

#[test]
fn ac_pg_13_pause_journals_then_suspends_every_process_and_resume_now_releases_without_a_new_proposal() {
    let mut h = Harness::new("ac13pause");
    let mut trees = two_heavy();
    h.tick(T0, critical(T0), &mut trees);
    let events = h.ladder.pause("200-1700000200", T0 + 1_000).unwrap();
    assert!(matches!(&events[0], LadderEvent::Paused { tree, decided_by: Decider::Owner, other: Some(other), until_ms }
        if tree.label == "playwright test" && other.label == "cargo build" && *until_ms == T0 + 1_000 + 5 * 60_000));
    assert!(h.fake.is_suspended(200) && h.fake.is_suspended(201));
    assert!(!h.fake.is_suspended(100));
    assert_eq!(h.fake.world().unjournaled_actions, 0, "each pause was on disk before the suspension");
    assert_eq!(journal::read_pauses(&h.dir.join(JOURNAL_FILE)).len(), 2);

    h.tick(T0 + 3_000, critical(T0), &mut trees);
    assert_eq!(trees[1].paused_until_ms, Some(T0 + 301_000));
    let view = h.ladder.view().pause;
    assert_eq!(view.paused.as_ref().map(|p| p.tree.label.as_str()), Some("playwright test"));
    assert!(view.proposal.is_none(), "one pause at a time");

    let events = h.ladder.resume("200-1700000200", T0 + 4_000).unwrap();
    assert!(matches!(&events[0], LadderEvent::Resumed { cause: ResumeCause::Owner, decided_by: Decider::Owner, reason: None, .. }));
    assert!(!h.fake.is_suspended(200) && !h.fake.is_suspended(201));
    assert!(journal::read_pauses(&h.dir.join(JOURNAL_FILE)).is_empty());
    h.tick(T0 + 6_000, critical(T0), &mut trees);
    assert!(h.ladder.view().pause.proposal.is_none(), "not paused again in the same episode");
    assert_eq!(h.ladder.resume("200-1700000200", T0 + 7_000).unwrap_err(), "Essa árvore não está pausada.");

    // Episódio novo: a escada pode propor de novo.
    h.tick(T0 + 90_000, calm(), &mut trees);
    h.tick(T0 + 92_000, critical(T0 + 92_000), &mut trees);
    assert_eq!(h.ladder.view().pause.proposal.map(|p| p.tree.label).as_deref(), Some("playwright test"));
}

#[test]
fn ac_pg_13_a_pause_resumes_when_the_other_finishes_memory_drops_below_attention_or_the_ceiling_arrives() {
    // O outro terminou.
    let mut h = Harness::new("ac13other");
    let mut trees = two_heavy();
    h.tick(T0, critical(T0), &mut trees);
    h.ladder.pause("200-1700000200", T0).unwrap();
    let mut only_paused = vec![playwright()];
    let events = h.tick(T0 + 2_000, critical(T0), &mut only_paused);
    assert!(events.iter().any(|e| matches!(e, LadderEvent::Resumed { cause: ResumeCause::OtherFinished, decided_by: Decider::Rule, .. })));
    assert!(!h.fake.is_suspended(200));

    // A memória caiu abaixo da atenção.
    let mut h = Harness::new("ac13calm");
    let mut trees = two_heavy();
    h.tick(T0, critical(T0), &mut trees);
    h.ladder.pause("200-1700000200", T0).unwrap();
    let still = h.tick(T0 + 2_000, attention(T0), &mut trees);
    assert!(!still.iter().any(|e| matches!(e, LadderEvent::Resumed { .. })), "attention is not below attention");
    let events = h.tick(T0 + 4_000, Some(classification(MemoryState::Normal, CpuState::Normal, Some(T0))), &mut trees);
    assert!(events.iter().any(|e| matches!(e, LadderEvent::Resumed { cause: ResumeCause::MemoryCalm, .. })));
    assert!(!h.fake.is_suspended(200));

    // O teto (pausa máxima de 2 min nas configurações).
    let mut h = Harness::new("ac13ceiling");
    h.config.pause_max_mins = 2;
    let mut trees = two_heavy();
    h.tick(T0, critical(T0), &mut trees);
    h.ladder.pause("200-1700000200", T0).unwrap();
    assert!(h.tick(T0 + 119_000, critical(T0), &mut trees).iter().all(|e| !matches!(e, LadderEvent::Resumed { .. })));
    let events = h.tick(T0 + 120_000, critical(T0), &mut trees);
    assert!(events.iter().any(|e| matches!(e, LadderEvent::Resumed { cause: ResumeCause::Ceiling, .. })));
    assert!(!h.fake.is_suspended(200));
}

#[test]
fn ac_pg_15_never_touch_and_guarded_trees_are_never_paused_or_killed_by_any_path() {
    let mut h = Harness::new("ac15paths");
    h.config.never_touch.push(NeverTouchItem { exe: Some("chrome.exe".to_string()), folder: None });
    let mut trees = vec![cargo(), playwright(), agent()];
    h.tick(T0, critical(T0), &mut trees);
    // O mais novo (playwright) tem um chrome.exe protegido: a proposta passa ao cargo.
    assert_eq!(h.ladder.view().pause.proposal.map(|p| p.tree.label).as_deref(), Some("cargo build"));
    let refused = h.ladder.pause("200-1700000200", T0 + 1_000).unwrap_err();
    assert!(refused.contains("nunca tocar"), "{refused}");
    let refused = h.ladder.kill(&["200-1700000200".to_string()], false, T0 + 1_000).unwrap_err();
    assert!(refused.contains("nunca tocar"), "{refused}");
    let refused = h.ladder.kill(&["400-1700000400".to_string()], false, T0 + 1_000).unwrap_err();
    assert!(refused.contains("CLI de agente"), "{refused}");
    assert!(h.fake.terminated().is_empty());
    assert!(!h.fake.is_suspended(200) && !h.fake.is_suspended(201) && !h.fake.is_suspended(400));
}

#[test]
fn ac_pg_14_stale_candidates_are_listed_and_killed_only_under_pressure_after_rechecking_each_one() {
    let mut h = Harness::new("ac14");
    let mut trees = vec![cargo(), forgotten_vite(), dev_server()];
    h.tick(T0, calm(), &mut trees);
    let candidates = h.ladder.view().stale.candidates;
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].mark.reason, "esquecido: porta 5173 aberta, sem terminal do Play há 46 min");
    assert_eq!(h.ladder.kill(&["500-1700000500".to_string()], true, T0 + 1_000).unwrap_err(), "A pressão passou: nada foi encerrado.");
    assert!(h.fake.terminated().is_empty(), "outside pressure step 3 never kills");

    h.tick(T0 + 2_000, critical(T0 + 2_000), &mut trees);
    // A árvore deixou de ser candidata entre o modal e a confirmação: não é encerrada.
    let ids = vec!["500-1700000500".to_string(), "300-1700000300".to_string()];
    let (report, events) = h.ladder.kill(&ids, true, T0 + 3_000).unwrap();
    assert_eq!(report.killed.iter().map(|t| t.label.as_str()).collect::<Vec<_>>(), ["vite"]);
    assert_eq!(report.freed_bytes, (0.9 * GB as f64) as u64);
    assert_eq!(report.refused[0].reason, "deixou de ser órfão, esquecido ou duplicado");
    assert_eq!(h.fake.terminated(), [500, 501], "root first, then the rest of the tree");
    assert!(events.iter().any(|e| matches!(e, LadderEvent::Killed { decided_by: Decider::Owner, .. })));
    let done = h.ladder.view().stale.done.expect("step 3 is done in this episode");
    assert_eq!(done.freed_bytes, report.freed_bytes);
}

#[test]
fn ac_pg_16_the_detail_kill_ends_active_work_any_time_but_never_a_target_that_changed() {
    let mut h = Harness::new("ac16");
    let mut trees = vec![cargo(), dev_server()];
    h.tick(T0, calm(), &mut trees);
    // RULE-13: o PID da raiz agora é de outro processo; nada é encerrado.
    h.fake.world().changed.insert(300);
    let refused = h.ladder.kill(&["300-1700000300".to_string()], false, T0 + 1_000).unwrap_err();
    assert!(refused.contains("o alvo mudou"), "{refused}");
    assert!(h.fake.terminated().is_empty());

    let (report, _) = h.ladder.kill(&["100-1700000100".to_string()], false, T0 + 2_000).unwrap();
    assert_eq!(report.killed[0].label, "cargo build");
    assert_eq!(h.fake.terminated(), [100, 101, 102]);
    assert!(h.ladder.view().stale.done.is_none(), "the detail kill is not step 3");
}

#[test]
fn ac_pg_16_killing_a_paused_tree_takes_its_pause_out_of_the_journal() {
    let mut h = Harness::new("ac16paused");
    let mut trees = two_heavy();
    h.tick(T0, critical(T0), &mut trees);
    h.ladder.pause("200-1700000200", T0).unwrap();
    h.ladder.kill(&["200-1700000200".to_string()], false, T0 + 1_000).unwrap();
    assert!(journal::read_pauses(&h.dir.join(JOURNAL_FILE)).is_empty());
    assert!(h.ladder.view().pause.paused.is_none());
}

#[test]
fn ac_pg_17_a_crash_during_a_pause_resumes_on_the_next_start_and_a_normal_exit_resumes_first() {
    let mut h = Harness::new("ac17pause");
    let mut trees = two_heavy();
    h.tick(T0, critical(T0), &mut trees);
    h.ladder.pause("200-1700000200", T0).unwrap();
    drop(h.ladder);
    let recovered = journal::recover(&h.fake, &h.dir);
    assert_eq!(recovered.resumed.len(), 2);
    assert!(!h.fake.is_suspended(200) && !h.fake.is_suspended(201));
    assert!(!h.dir.join(JOURNAL_FILE).exists());

    // Saída normal: sob o lock do diário, retoma e para a escada.
    let dir = temp_dir("ac17pauseexit");
    let fake = FakeControl::default();
    let journal = Arc::new(Mutex::new(ActionJournal::new(&dir)));
    let halted = Arc::new(AtomicBool::new(false));
    let mut ladder = Ladder::new(Box::new(fake.clone()), Arc::clone(&journal), Arc::clone(&halted));
    let config = PressureConfig::default();
    let mut trees = two_heavy();
    ladder.tick(&TickInput { now_ms: T0, classification: critical(T0), processes_ok: true, config: &config, away_mode: false }, &mut trees);
    ladder.pause("200-1700000200", T0).unwrap();
    {
        let mut journal = journal.lock().unwrap();
        halted.store(true, Ordering::SeqCst);
        journal::release_all(&fake, &mut journal);
    }
    assert!(!fake.is_suspended(200));
    assert!(ladder.pause("100-1700000100", T0 + 1_000).is_err(), "nothing new after the exit");
    assert!(!fake.is_suspended(100));
}

#[test]
fn journal_keeps_pauses_and_brakes_in_one_file() {
    let dir = temp_dir("journalpause");
    let mut journal = ActionJournal::new(&dir);
    let key = ProcessKey { pid: 7, started_at_s: 70 };
    journal.record(journal::JournalEntry { key, original: Priority::Normal, level: BrakeLevel::Brake, at_ms: 1 }).unwrap();
    journal.record_pause(PauseEntry { key, tree_id: "7-70".to_string(), paused_at_ms: 2, until_ms: 300_002 }).unwrap();
    let path = dir.join(JOURNAL_FILE);
    assert_eq!(journal::read_entries(&path).len(), 1);
    assert_eq!(journal::read_pauses(&path)[0].until_ms, 300_002);
    journal.forget(&key).unwrap();
    assert!(path.exists(), "the pause is still applied");
    journal.forget_pause(&key).unwrap();
    assert!(!path.exists());
}

#[test]
fn br_01_the_agent_spike_lets_step_2_pause_without_confirmation_only_in_away_mode() {
    // researchs/resource-pressure-spike-2026/summary.md: both agents survived a 3 min pause.
    const { assert!(AUTO_PAUSE_WHEN_AWAY) };
    assert!(pause_needs_confirmation(false), "with the owner present step 2 always asks");
    assert!(!pause_needs_confirmation(true));
}

#[test]
fn ac_pg_18_pause_resume_and_kill_are_audited_with_the_decider_and_the_reason() {
    let mut h = Harness::new("ac18relief");
    let mut trees = vec![cargo(), playwright(), forgotten_vite()];
    h.tick(T0, critical(T0), &mut trees);
    let mut events = h.ladder.pause("200-1700000200", T0).unwrap();
    events.extend(h.ladder.resume("200-1700000200", T0 + 1_000).unwrap());
    events.extend(h.ladder.kill(&["500-1700000500".to_string()], true, T0 + 2_000).unwrap().1);
    let mut trail = AuditTrail::default();
    trail.collect(&events, Reading { memory_pct: Some(91.0), cpu_pct: Some(40.0) }, false);
    let lines = trail.finish(Reading { memory_pct: Some(88.0), cpu_pct: Some(35.0) });
    let kinds: Vec<_> = lines.iter().map(|l| (l.action, l.decided_by.as_str())).collect();
    assert_eq!(kinds, [(PressureAuditKind::Pause, "owner"), (PressureAuditKind::Resume, "owner"), (PressureAuditKind::Kill, "owner")]);
    assert_eq!(lines[0].reason.as_deref(), Some("até cargo build em aioson-play terminar"));
    assert_eq!(lines[1].reason.as_deref(), Some("retomado pelo dono"));
    assert!(lines[2].reason.as_deref().unwrap().starts_with("esquecido: porta 5173"));
    assert!(lines.iter().all(|l| l.memory_before_pct == Some(91.0) && l.memory_after_pct == Some(88.0)));
}

#[test]
fn windows_control_suspends_resumes_and_terminates_a_real_process_after_checking_its_creation_time() {
    let mut child = std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
    let key = ProcessKey { pid: child.id(), started_at_s: started_at_s(child.id()) };
    let control = WindowsControl;
    let reused = ProcessKey { pid: key.pid, started_at_s: key.started_at_s - 120 };
    assert_eq!(control.suspend(reused).unwrap_err().kind, ControlErrorKind::TargetChanged);
    assert_eq!(control.terminate(reused).unwrap_err().kind, ControlErrorKind::TargetChanged);
    control.suspend(key).unwrap();
    control.resume(key).unwrap();
    assert!(child.try_wait().unwrap().is_none(), "still alive after the pause");
    control.terminate(key).unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success());
    assert_eq!(control.resume(key).unwrap_err().kind, ControlErrorKind::Gone);
}

// ---------- modo ausente (AC-PG-36) ----------

#[test]
fn ac_pg_36_away_mode_pauses_the_newest_heavy_tree_and_kills_stale_trees_without_confirmation() {
    let mut h = Harness::new("ac36away");
    h.away = true;
    let mut trees = vec![cargo(), playwright(), forgotten_vite()];
    // Sem pressão, nem o modo ausente age.
    let quiet = h.tick(T0, calm(), &mut trees);
    assert!(!quiet.iter().any(|e| matches!(e, LadderEvent::Paused { .. } | LadderEvent::Killed { .. })));
    assert!(h.fake.terminated().is_empty());

    let events = h.tick(T0 + 2_000, critical(T0 + 2_000), &mut trees);
    assert!(events.iter().any(|e| matches!(e, LadderEvent::Braked { decided_by: Decider::Rule, .. })), "step 1 still acts");
    assert!(
        events.iter().any(|e| matches!(e, LadderEvent::Paused { tree, decided_by: Decider::Rule, .. } if tree.label == "playwright test")),
        "step 2 pauses on its own (BR-01 spike allowed it)"
    );
    assert!(h.fake.is_suspended(200) && h.fake.is_suspended(201));
    assert!(!h.fake.is_suspended(100), "the older heavy tree keeps running");
    assert_eq!(h.fake.world().unjournaled_actions, 0, "each pause was journaled before the suspension");
    assert!(
        events.iter().any(|e| matches!(e, LadderEvent::Killed { tree, decided_by: Decider::Rule, freed_bytes, .. }
            if tree.label == "vite" && *freed_bytes > 0)),
        "step 3 kills the forgotten dev server on its own"
    );
    assert_eq!(h.fake.terminated(), vec![500, 501]);
    assert_eq!(h.ladder.view().stale.done.map(|d| d.trees.len()), Some(1));

    // O mesmo episódio não pausa nem encerra de novo.
    let mut left = vec![cargo(), playwright()];
    let again = h.tick(T0 + 4_000, critical(T0 + 2_000), &mut left);
    assert!(!again.iter().any(|e| matches!(e, LadderEvent::Paused { .. } | LadderEvent::Killed { .. })));
}

#[test]
fn ac_pg_36_with_the_owner_present_steps_2_and_3_only_propose() {
    let mut h = Harness::new("ac36present");
    let mut trees = vec![cargo(), playwright(), forgotten_vite()];
    h.tick(T0, critical(T0), &mut trees);
    h.tick(T0 + 2_000, critical(T0), &mut trees);
    assert!(!h.fake.is_suspended(200));
    assert!(h.fake.terminated().is_empty());
    let view = h.ladder.view();
    assert!(view.pause.proposal.is_some());
    assert_eq!(view.stale.candidates.len(), 1);
}

#[test]
fn ac_pg_36_rule_05_away_mode_never_pauses_or_kills_never_touch_guarded_agents_or_databases() {
    let mut h = Harness::new("ac36guard");
    h.away = true;
    h.config.never_touch.push(NeverTouchItem { exe: Some("chrome.exe".to_string()), folder: None });
    let mut protected_vite = forgotten_vite();
    protected_vite.guard = Some("banco de dados".to_string());
    let mut trees = vec![cargo(), playwright(), agent(), protected_vite];
    h.tick(T0, critical(T0), &mut trees);
    h.tick(T0 + 2_000, critical(T0), &mut trees);
    assert!(!h.fake.is_suspended(200) && !h.fake.is_suspended(201), "playwright has chrome.exe in never-touch");
    assert!(!h.fake.is_suspended(400), "agent CLI");
    assert!(h.fake.terminated().is_empty(), "the guarded stale tree stays");
}

#[test]
fn ac_pg_36_br_02_a_refused_away_kill_is_tried_at_most_once_more_and_the_ladder_counts_as_exhausted() {
    let mut h = Harness::new("ac36refused");
    h.away = true;
    h.fake.world().denied.insert(500);
    let mut trees = vec![cargo(), forgotten_vite()];
    let first = h.tick(T0, critical(T0), &mut trees);
    assert!(first.iter().any(|e| matches!(e, LadderEvent::KillRefused { decided_by: Decider::Rule, reason, .. } if reason.contains("acesso negado"))));
    let second = h.tick(T0 + 2_000, critical(T0), &mut trees);
    assert!(second.iter().any(|e| matches!(e, LadderEvent::KillRefused { .. })), "one more attempt");
    let third = h.tick(T0 + 4_000, critical(T0), &mut trees);
    assert!(!third.iter().any(|e| matches!(e, LadderEvent::KillRefused { .. })), "no third attempt in the episode");
    assert!(h.ladder.is_exhausted(true), "every step allowed away already acted or has no target");
}

#[test]
fn ac_pg_41_an_ai_brake_lasts_the_episode_and_leaves_with_it() {
    let mut h = Harness::new("ai-brake");
    let mut trees = vec![cargo(), playwright()];
    h.tick(T0, critical(T0), &mut trees);
    let config = h.config.clone();
    let events = h.ladder.brake_as(&playwright().id, T0 + 2_000, &config, Decider::Ai).unwrap();
    assert!(matches!(events.last(), Some(LadderEvent::Braked { decided_by: Decider::Ai, .. })));
    assert!(h.fake.efficiency_of(200), "sugerido pela IA: Efficiency mode aplicado");

    let events = h.tick(T0 + 4_000, calm(), &mut trees);
    assert!(events.iter().any(
        |e| matches!(e, LadderEvent::Released { tree, cause: ReleaseCause::PressureGone, .. } if tree.id == playwright().id)
    ));
    assert!(!h.fake.efficiency_of(200), "o freio da IA sai no fim do episódio");
}

// ---------- app-i18n: as decisões leem códigos, não o texto (AC-app-i18n-17, RULE-app-i18n-07) ----------

use aioson_os_monitor_lib::i18n;
use aioson_os_monitor_lib::pressure::emergency::{EmergencyEvent, EmergencyKind, EmergencyTarget};
use aioson_os_monitor_lib::pressure::ladder::TreeRef;

/// O vite esquecido com o motivo e a origem em inglês: nenhuma palavra em português para casar.
fn forgotten_vite_in_english() -> WorkTree {
    let mut vite = forgotten_vite();
    vite.origin = Some("Play terminal already closed".to_string());
    vite.stale = Some(StaleMark { kind: StaleKind::Forgotten, reason: "forgotten: port 5173 open, no Play terminal for 46 min".to_string() });
    vite
}

#[test]
fn ac_app_i18n_17_in_english_a_stale_kill_carries_the_mark_kind_to_the_event_and_the_audit_line() {
    i18n::with_language("en", || {
        let mut h = Harness::new("i18n17kill");
        h.away = true;
        let mut trees = vec![cargo(), playwright(), forgotten_vite_in_english()];
        let events = h.tick(T0 + 2_000, critical(T0 + 2_000), &mut trees);
        let stale = events.iter().find_map(|e| match e {
            LadderEvent::Killed { tree, stale, .. } if tree.label == "vite" => Some(*stale),
            _ => None,
        });
        assert_eq!(stale, Some(Some(StaleKind::Forgotten)), "step 3 kills the forgotten server and names its kind as a code");

        let mut trail = AuditTrail::default();
        trail.collect(&events, Reading { memory_pct: Some(93.0), cpu_pct: Some(40.0) }, true);
        let kill = trail.finish(Reading::default()).into_iter().find(|l| l.action == PressureAuditKind::Kill).expect("the kill is audited");
        assert_eq!(kill.stale_kind, Some(StaleKind::Forgotten));
        assert_eq!(serde_json::to_value(&kill).unwrap()["staleKind"], "forgotten", "the screens read the code by this name");
    });
}

#[test]
fn ac_app_i18n_17_an_owner_kill_of_a_tree_without_a_mark_records_no_stale_kind() {
    let mut h = Harness::new("i18n17owner");
    let mut trees = vec![cargo(), playwright()];
    h.tick(T0, critical(T0), &mut trees);
    let (_, events) = h.ladder.kill(&[cargo().id], false, T0 + 1_000).unwrap();
    assert!(events.iter().any(|e| matches!(e, LadderEvent::Killed { stale: None, .. })), "{events:?}");
}

/// O encerramento da emergência de um alvo com a origem dada (texto e código).
fn emergency_kill_of(origin: &str, origin_kind: OriginKind) -> EmergencyEvent {
    EmergencyEvent::Killed {
        kind: EmergencyKind::Memory,
        target: EmergencyTarget {
            tree: TreeRef::from(&playwright()),
            process: None,
            memory_bytes: 2 * GB,
            growth_mb_per_min: 0.0,
            origin: Some(origin.to_string()),
            origin_kind: Some(origin_kind),
            keys: Vec::new(),
        },
        decided_by: Decider::Rule,
        threshold_pct: 95.0,
        before: Reading { memory_pct: Some(96.0), cpu_pct: None },
    }
}

#[test]
fn ac_app_i18n_17_the_emergency_notification_warns_the_agent_session_by_its_origin_code() {
    let reading = Reading { memory_pct: Some(96.0), cpu_pct: None };
    let english = i18n::with_language("en", || alerts::emergency_notices(&[emergency_kill_of("claude · session of aioson-play", OriginKind::Agent)], reading));
    assert!(english[0].body.contains("claude · session of aioson-play"), "the agent session is warned in English too: {}", english[0].body);

    let portuguese = alerts::emergency_notices(&[emergency_kill_of("claude · sessão do aioson-play", OriginKind::Agent)], reading);
    assert!(portuguese[0].body.ends_with("claude · sessão do aioson-play recebe o aviso no próximo comando."), "{}", portuguese[0].body);

    let terminal = alerts::emergency_notices(&[emergency_kill_of("terminal do Play", OriginKind::Terminal)], reading);
    assert!(!terminal[0].body.contains("terminal do Play"), "a Play terminal has no session to warn: {}", terminal[0].body);
}

// ---------- app-i18n: recusas e erros da escada no idioma em uso (AC-app-i18n-06) ----------

#[test]
fn ac_app_i18n_06_in_english_guarded_and_never_touch_refusals_read_in_english() {
    i18n::with_language("en", || {
        let mut config = PressureConfig::default();
        let mut guarded_tree = agent();
        guarded_tree.guard = Some("agent CLI".to_string());
        assert_eq!(
            may_pause_or_kill(&guarded_tree, &config).unwrap_err(),
            "Protected by default (agent CLI): never paused or killed. Only the brake is allowed."
        );
        config.never_touch.push(NeverTouchItem { exe: Some("chrome.exe".to_string()), folder: None });
        assert_eq!(
            may_pause_or_kill(&playwright(), &config).unwrap_err(),
            "\"chrome.exe\" is on your \"never touch\" list. Only the brake is allowed."
        );
    });
}

#[test]
fn ac_app_i18n_06_in_english_a_brake_without_a_good_reading_says_so_in_english() {
    i18n::with_language("en", || {
        let mut h = Harness::new("i18n06read");
        let mut trees = vec![cargo()];
        let input = TickInput { now_ms: T0, classification: critical(T0), processes_ok: false, config: &h.config, away_mode: false };
        h.ladder.tick(&input, &mut trees);
        assert_eq!(
            h.ladder.brake(&trees[0].id, T0, &PressureConfig::default()).unwrap_err(),
            "No good memory and process reading right now. Try again in a moment."
        );
        let input = TickInput { now_ms: T0 + 2_000, classification: critical(T0), processes_ok: true, config: &h.config, away_mode: false };
        h.ladder.tick(&input, &mut trees);
        assert_eq!(h.ladder.release("missing", T0 + 2_000, &PressureConfig::default()).unwrap_err(), "The brake is already off.");
    });
}
