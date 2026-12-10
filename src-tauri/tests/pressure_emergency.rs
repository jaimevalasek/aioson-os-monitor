//! Degrau 4, a emergência (AC-PG-17, AC-PG-20 a AC-PG-25; RULE-13, RULE-14): culpado, contagem de
//! 15 s no núcleo, conferência ao executar, "Cancelar" com rearme em 2 min, modo ausente, espera de
//! 30 s, limite de 3 por episódio, recusa sem troca de alvo, teto de CPU com diário e processo
//! descontrolado, sobre um controle falso do Windows; e o teto real por job object num processo de
//! verdade.
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use aioson_os_monitor_lib::pressure::alerts::{self, AuditTrail, Reading};
use aioson_os_monitor_lib::pressure::classify::{Classification, Classifier, CpuState, MemoryState, Observation, RiseTracker, Thresholds};
use aioson_os_monitor_lib::pressure::config::{NeverTouchItem, PressureConfig};
use aioson_os_monitor_lib::pressure::control::{ControlError, ControlErrorKind, Priority, ProcessControl, ProcessKey, WindowsControl};
use aioson_os_monitor_lib::pressure::cpu_cap;
use aioson_os_monitor_lib::pressure::emergency::{
    COOLDOWN_MS, COUNTDOWN_MS, Emergency, EmergencyEvent, EmergencyInput, EmergencyKind, MAX_KILLS_PER_EPISODE, REARM_AFTER_CANCEL_MS,
    RUNAWAY_HOLD_MS,
};
use aioson_os_monitor_lib::pressure::journal::{self, ActionJournal, CapEntry, JOURNAL_FILE};
use aioson_os_monitor_lib::pressure::ladder::Decider;
use aioson_os_monitor_lib::pressure::trees::{OriginKind, OutsideGroup, TreeKind, TreeMember, WorkTree};

const GB: u64 = 1 << 30;
const T0: u64 = 1_700_000_000_000;
const EPISODE: u64 = T0 - 60_000;
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("aioson-os-monitor-emergency-{name}-{}-{}-{nanos}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// O Windows de mentira: encerramentos, recusas, tetos e o diário em disco na hora de cada teto.
#[derive(Default)]
struct World {
    terminated: Vec<u32>,
    denied: HashSet<u32>,
    gone: HashSet<u32>,
    caps: Vec<(ProcessKey, Vec<ProcessKey>, u32)>,
    released: Vec<String>,
    journal_dir: Option<PathBuf>,
    /// O teto foi criado antes de o diário ter a linha dele.
    unjournaled_caps: usize,
}

#[derive(Clone, Default)]
struct FakeControl(Arc<Mutex<World>>);

impl FakeControl {
    fn world(&self) -> std::sync::MutexGuard<'_, World> {
        self.0.lock().unwrap()
    }

    fn terminated(&self) -> Vec<u32> {
        self.world().terminated.clone()
    }
}

impl ProcessControl for FakeControl {
    fn priority(&self, _key: ProcessKey) -> Result<Priority, ControlError> {
        Ok(Priority::Normal)
    }

    fn set_priority(&self, _key: ProcessKey, _priority: Priority) -> Result<(), ControlError> {
        Ok(())
    }

    fn set_efficiency(&self, _key: ProcessKey, _on: bool) -> Result<(), ControlError> {
        Ok(())
    }

    fn suspend(&self, _key: ProcessKey) -> Result<(), ControlError> {
        Ok(())
    }

    fn resume(&self, _key: ProcessKey) -> Result<(), ControlError> {
        Ok(())
    }

    fn terminate(&self, key: ProcessKey) -> Result<(), ControlError> {
        let mut world = self.world();
        if world.gone.contains(&key.pid) {
            return Err(ControlError::new(ControlErrorKind::TargetChanged, "o alvo mudou: o PID agora é de outro processo"));
        }
        if world.denied.contains(&key.pid) {
            return Err(ControlError::new(ControlErrorKind::Denied, "o Windows recusou encerrar o processo (acesso negado)"));
        }
        world.terminated.push(key.pid);
        Ok(())
    }

    fn cap_cpu(&self, root: ProcessKey, members: &[ProcessKey], rate_pct: u32) -> Result<String, ControlError> {
        let mut world = self.world();
        if let Some(dir) = world.journal_dir.clone() {
            let text = fs::read_to_string(dir.join(JOURNAL_FILE)).unwrap_or_default();
            if !text.contains("jobName") {
                world.unjournaled_caps += 1;
            }
        }
        world.caps.push((root, members.to_vec(), rate_pct));
        Ok(cpu_cap::job_name(root))
    }

    fn release_cap(&self, job_name: &str) -> Result<(), ControlError> {
        self.world().released.push(job_name.to_string());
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

/// Uma árvore de trabalho com a raiz `root` e os filhos dados (`pid`, nome).
fn work(root: u32, label: &str, project: &str, memory_gb: f64, growth: f64, kids: &[(u32, &str)]) -> WorkTree {
    let root_name = format!("{}.exe", label.split(' ').next().unwrap());
    let mut members = vec![member(root, Some(1), &root_name)];
    members.extend(kids.iter().map(|(pid, name)| member(*pid, Some(root), name)));
    let heavy = memory_gb >= 1.0;
    WorkTree {
        id: format!("{root}-{}", 1_700_000_000 + u64::from(root)),
        root_pid: root,
        root_started_at_s: 1_700_000_000 + u64::from(root),
        kind: TreeKind::Work,
        label: label.to_string(),
        project: project.to_string(),
        command: label.to_string(),
        cwd: format!(r"C:\dev\{project}"),
        processes: Vec::new(),
        process_count: members.len(),
        memory_bytes: (memory_gb * GB as f64) as u64,
        cpu_pct: 10.0,
        age_secs: 600,
        growth_mb_per_min: growth,
        ports: Vec::new(),
        origin: Some(format!("claude · sessão do {project}")),
        origin_kind: Some(OriginKind::Agent),
        guard: None,
        stale: None,
        is_build_or_test: true,
        is_heavy: heavy,
        brake: None,
        never_touch: None,
        paused_until_ms: None,
        origin_agent: Some(ProcessKey { pid: 9, started_at_s: 1_700_000_009 }),
        origin_cli: Some("claude".to_string()),
        members,
    }
}

fn cargo() -> WorkTree {
    work(100, "cargo build", "aioson-play", 6.8, 40.0, &[(101, "rustc.exe")])
}

fn playwright() -> WorkTree {
    work(200, "playwright test", "aioson-os-monitor", 3.1, 210.0, &[(201, "chrome.exe")])
}

fn agent_tree() -> WorkTree {
    let mut tree = work(400, "claude", "aioson-play", 9.0, 900.0, &[]);
    tree.kind = TreeKind::Agent;
    tree.guard = Some("CLI de agente".to_string());
    tree
}

fn classification(memory: MemoryState, cpu: CpuState) -> Classification {
    Classification { memory, cpu, cpu_high_since_ms: None, episode_started_at_ms: Some(EPISODE) }
}

fn emergency_memory() -> Option<Classification> {
    Some(classification(MemoryState::Emergency, CpuState::Normal))
}

fn critical() -> Option<Classification> {
    Some(classification(MemoryState::Critical, CpuState::Normal))
}

fn reading(memory: f64) -> Reading {
    Reading { memory_pct: Some(memory), cpu_pct: Some(60.0) }
}

struct Rig {
    control: FakeControl,
    emergency: Emergency,
    halted: Arc<AtomicBool>,
    dir: PathBuf,
    config: PressureConfig,
    outside: Vec<OutsideGroup>,
    away: bool,
}

impl Rig {
    fn new(name: &str) -> Self {
        let dir = temp_dir(name);
        let control = FakeControl::default();
        control.world().journal_dir = Some(dir.clone());
        let journal = Arc::new(Mutex::new(ActionJournal::new(&dir)));
        let halted = Arc::new(AtomicBool::new(false));
        let emergency = Emergency::new(Box::new(control.clone()), journal, Arc::clone(&halted), 16);
        Self {
            control,
            emergency,
            halted,
            dir,
            config: PressureConfig::default(),
            outside: vec![OutsideGroup { name: "vmmemWSL".to_string(), memory_bytes: 8 * GB, count: 1 }],
            away: false,
        }
    }

    fn tick(&mut self, now: u64, classification: Option<Classification>, trees: Option<&[WorkTree]>, memory: f64) -> Vec<EmergencyEvent> {
        self.emergency.follow(&EmergencyInput {
            now_ms: now,
            classification,
            reading: reading(memory),
            trees,
            outside: &self.outside,
            config: &self.config,
            away_mode: self.away,
        })
    }
}

fn started(events: &[EmergencyEvent]) -> Option<(String, u64)> {
    events.iter().find_map(|event| match event {
        EmergencyEvent::CountdownStarted { target, deadline_ms, .. } => Some((target.tree.label.clone(), *deadline_ms)),
        _ => None,
    })
}

fn killed(events: &[EmergencyEvent]) -> Option<(String, Decider)> {
    events.iter().find_map(|event| match event {
        EmergencyEvent::Killed { target, decided_by, .. } => Some((target.tree.label.clone(), *decided_by)),
        _ => None,
    })
}

fn skipped(events: &[EmergencyEvent]) -> Option<String> {
    events.iter().find_map(|event| match event {
        EmergencyEvent::Skipped { reason, .. } => Some(reason.clone()),
        _ => None,
    })
}

// ---------- AC-PG-20: emergência e culpado ----------

#[test]
fn ac_pg_20_the_culprit_is_the_heavy_work_tree_growing_fastest_never_an_agent_cli() {
    let mut rig = Rig::new("culprit");
    let trees = [cargo(), playwright(), agent_tree()];
    let events = rig.tick(T0, emergency_memory(), Some(&trees), 96.0);
    let (label, deadline) = started(&events).expect("a countdown starts");
    assert_eq!(label, "playwright test", "+210 MB/min beats cargo's +40 MB/min; the agent CLI is never a target");
    assert_eq!(deadline, T0 + 15_000);
    assert!(rig.control.terminated().is_empty(), "nothing is killed when the countdown starts");
}

#[test]
fn ac_pg_20_without_growth_the_culprit_is_the_tree_using_most_memory() {
    let mut rig = Rig::new("no-growth");
    let mut a = cargo();
    a.growth_mb_per_min = 0.0;
    let mut b = playwright();
    b.growth_mb_per_min = 0.4;
    let events = rig.tick(T0, emergency_memory(), Some(&[a, b]), 96.0);
    assert_eq!(started(&events).unwrap().0, "cargo build", "no real growth: 6.8 GB beats 3.1 GB");
}

#[test]
fn ac_pg_20_br_05_a_never_touch_tree_passes_the_culprit_to_the_next_heavy_work() {
    let mut rig = Rig::new("never-touch");
    rig.config.never_touch.push(NeverTouchItem { exe: Some("playwright.exe".to_string()), folder: None });
    let events = rig.tick(T0, emergency_memory(), Some(&[cargo(), playwright()]), 96.0);
    assert_eq!(started(&events).unwrap().0, "cargo build");
}

#[test]
fn ac_pg_20_br_04_without_heavy_work_nothing_is_killed_and_the_view_says_so_with_the_top_outside_group() {
    let mut rig = Rig::new("nothing");
    let mut light = cargo();
    light.memory_bytes = GB / 2;
    light.is_heavy = false;
    let events = rig.tick(T0, emergency_memory(), Some(&[light, agent_tree()]), 97.0);
    assert!(started(&events).is_none());
    let view = rig.emergency.view();
    assert!(view.nothing_to_kill);
    assert_eq!(view.kind, Some(EmergencyKind::Memory));
    assert_eq!(view.outside_top.unwrap().name, "vmmemWSL");
    rig.tick(T0 + 20_000, emergency_memory(), Some(&[agent_tree()]), 97.0);
    assert!(rig.control.terminated().is_empty());
}

// ---------- AC-PG-21: contagem no núcleo e conferência ----------

#[test]
fn ac_pg_21_the_core_kills_the_same_target_at_15_s_root_first_when_the_emergency_holds() {
    let mut rig = Rig::new("kill-at-15");
    let trees = [cargo(), playwright()];
    rig.tick(T0, emergency_memory(), Some(&trees), 96.0);
    assert_eq!(rig.emergency.deadline_ms(), Some(T0 + COUNTDOWN_MS));
    let events = rig.tick(T0 + 14_000, emergency_memory(), Some(&trees), 96.0);
    assert!(killed(&events).is_none(), "not before 15 s");
    let events = rig.tick(T0 + 15_000, emergency_memory(), Some(&trees), 96.0);
    assert_eq!(killed(&events), Some(("playwright test".to_string(), Decider::Rule)));
    assert_eq!(rig.control.terminated(), vec![200, 201], "the root first, then the rest of the tree");
    assert!(rig.emergency.view().countdown.is_none());
}

#[test]
fn ac_pg_21_br_20_when_the_emergency_passed_at_15_s_nothing_is_killed_and_the_reason_is_recorded() {
    let mut rig = Rig::new("passed");
    let trees = [cargo(), playwright()];
    rig.tick(T0, emergency_memory(), Some(&trees), 96.0);
    let events = rig.tick(T0 + 8_000, critical(), Some(&trees), 91.0);
    assert_eq!(skipped(&events).as_deref(), Some("a emergência passou antes dos 15 s"));
    let events = rig.tick(T0 + 15_000, critical(), Some(&trees), 91.0);
    assert!(killed(&events).is_none());
    assert!(rig.control.terminated().is_empty());
    assert_eq!(rig.emergency.view().skipped.unwrap().reason, "a emergência passou antes dos 15 s");
}

#[test]
fn ac_pg_21_br_20_when_the_target_changed_at_15_s_nothing_is_killed() {
    let mut rig = Rig::new("changed");
    rig.tick(T0, emergency_memory(), Some(&[cargo(), playwright()]), 96.0);
    // O PID 200 agora é de outro processo: a árvore tem outro id (outro horário de criação).
    let mut reused = playwright();
    reused.root_started_at_s += 500;
    reused.id = format!("200-{}", reused.root_started_at_s);
    reused.members[0].key.started_at_s += 500;
    let events = rig.tick(T0 + 15_000, emergency_memory(), Some(&[cargo(), reused]), 96.0);
    assert_eq!(skipped(&events).as_deref(), Some("o alvo mudou ou já terminou"));
    assert!(rig.control.terminated().is_empty(), "the same PID with another creation time is never killed");
}

#[test]
fn ac_pg_21_a_process_whose_creation_time_changed_at_terminate_is_not_killed() {
    let mut rig = Rig::new("pid-reused");
    let trees = [cargo(), playwright()];
    rig.tick(T0, emergency_memory(), Some(&trees), 96.0);
    rig.control.world().gone.insert(200);
    let events = rig.tick(T0 + 15_000, emergency_memory(), Some(&trees), 96.0);
    assert!(skipped(&events).unwrap().contains("o alvo mudou"));
    assert!(rig.control.terminated().is_empty());
}

#[test]
fn ac_pg_33_br_22_a_failed_memory_reading_disarms_the_countdown() {
    let mut rig = Rig::new("reading-failed");
    let trees = [cargo(), playwright()];
    rig.tick(T0, emergency_memory(), Some(&trees), 96.0);
    let events = rig.tick(T0 + 4_000, None, Some(&trees), 0.0);
    assert!(skipped(&events).unwrap().contains("sem leitura de memória e CPU"));
    assert!(rig.emergency.view().countdown.is_none());
    rig.tick(T0 + 16_000, None, Some(&trees), 0.0);
    assert!(rig.control.terminated().is_empty());
}

#[test]
fn ac_pg_33_br_21_a_failed_process_reading_disarms_the_countdown() {
    let mut rig = Rig::new("processes-failed");
    rig.tick(T0, emergency_memory(), Some(&[cargo(), playwright()]), 96.0);
    let events = rig.tick(T0 + 4_000, emergency_memory(), None, 96.0);
    assert!(skipped(&events).unwrap().contains("sem leitura dos processos"));
    assert!(rig.control.terminated().is_empty());
}

#[test]
fn ac_pg_21_kill_now_checks_and_kills_before_15_s() {
    let mut rig = Rig::new("kill-now");
    let trees = [cargo(), playwright()];
    rig.tick(T0, emergency_memory(), Some(&trees), 96.0);
    rig.tick(T0 + 3_000, emergency_memory(), Some(&trees), 96.0);
    let events = rig.emergency.kill_now(T0 + 3_000).unwrap();
    assert_eq!(killed(&events), Some(("playwright test".to_string(), Decider::Owner)));
    assert_eq!(rig.control.terminated(), vec![200, 201]);
    assert!(rig.emergency.kill_now(T0 + 4_000).is_err(), "no countdown left");
}

// ---------- AC-PG-22: "Cancelar" ----------

#[test]
fn ac_pg_22_cancel_disarms_records_the_owner_and_rearms_after_2_min_if_the_emergency_continues() {
    let mut rig = Rig::new("cancel");
    let trees = [cargo(), playwright()];
    rig.tick(T0, emergency_memory(), Some(&trees), 96.0);
    let events = rig.emergency.cancel(T0 + 5_000).unwrap();
    assert!(matches!(&events[0], EmergencyEvent::Cancelled { rearm_at_ms, .. } if *rearm_at_ms == T0 + 5_000 + REARM_AFTER_CANCEL_MS));
    let view = rig.emergency.view();
    assert_eq!(view.cancelled.as_ref().unwrap().at_ms, T0 + 5_000);
    assert!(view.countdown.is_none());
    // Dentro dos 2 min, nada arma e nada é encerrado.
    for at in [T0 + 15_000, T0 + 60_000, T0 + 124_000] {
        let events = rig.tick(at, emergency_memory(), Some(&trees), 96.0);
        assert!(started(&events).is_none() && killed(&events).is_none());
    }
    let events = rig.tick(T0 + 5_000 + REARM_AFTER_CANCEL_MS, emergency_memory(), Some(&trees), 96.0);
    assert!(started(&events).is_some(), "rearmed after 2 min with the emergency still on");
    assert!(rig.control.terminated().is_empty());
    assert!(rig.emergency.cancel(T0 + 200_000).is_ok());
    assert!(rig.emergency.cancel(T0 + 200_001).is_err(), "nothing left to cancel");
}

// ---------- AC-PG-23: modo ausente ----------

#[test]
fn ac_pg_23_br_07_away_mode_kills_at_once_without_a_countdown() {
    let mut rig = Rig::new("away");
    rig.away = true;
    let events = rig.tick(T0, emergency_memory(), Some(&[cargo(), playwright()]), 96.0);
    assert!(started(&events).is_none());
    assert_eq!(killed(&events), Some(("playwright test".to_string(), Decider::Rule)));
    assert_eq!(rig.control.terminated(), vec![200, 201]);
}

#[test]
fn ac_pg_23_away_mode_never_kills_a_protected_tree() {
    let mut rig = Rig::new("away-protected");
    rig.away = true;
    rig.config.never_touch.push(NeverTouchItem { exe: None, folder: Some(r"C:\dev\aioson-play".to_string()) });
    let events = rig.tick(T0, emergency_memory(), Some(&[cargo(), playwright(), agent_tree()]), 96.0);
    assert!(killed(&events).is_none(), "every member runs under the protected folder");
    assert!(rig.emergency.view().nothing_to_kill);
}

// ---------- AC-PG-24: depois do encerramento, espera e limite ----------

#[test]
fn ac_pg_24_after_a_kill_the_view_has_memory_before_and_after_and_waits_30_s() {
    let mut rig = Rig::new("relieved");
    let trees = [cargo(), playwright()];
    rig.tick(T0, emergency_memory(), Some(&trees), 96.0);
    rig.tick(T0 + 15_000, emergency_memory(), Some(&trees), 96.0);
    let only_cargo = [cargo()];
    rig.tick(T0 + 17_000, emergency_memory(), Some(&only_cargo), 93.0);
    let kill = rig.emergency.view().last_kill.unwrap();
    assert_eq!(kill.memory_before_pct, Some(96.0));
    assert_eq!(kill.memory_after_pct, Some(93.0));
    assert_eq!(kill.target.origin.as_deref(), Some("claude · sessão do aioson-os-monitor"));
    // Espera de 30 s: a emergência continua, e nada arma antes.
    let events = rig.tick(T0 + 15_000 + COOLDOWN_MS - 1_000, emergency_memory(), Some(&only_cargo), 96.0);
    assert!(started(&events).is_none());
    let events = rig.tick(T0 + 15_000 + COOLDOWN_MS, emergency_memory(), Some(&only_cargo), 96.0);
    assert_eq!(started(&events).unwrap().0, "cargo build");
}

#[test]
fn ac_pg_24_br_23_three_kills_in_an_episode_stop_the_emergency_and_notify() {
    let mut rig = Rig::new("limit");
    rig.away = true;
    let mut now = T0;
    let mut all = Vec::new();
    for root in [100u32, 200, 300, 500] {
        let tree = work(root, "cargo build", &format!("p{root}"), 2.0, 50.0, &[]);
        all.extend(rig.tick(now, emergency_memory(), Some(&[tree]), 96.0));
        now += COOLDOWN_MS;
    }
    assert_eq!(rig.control.terminated(), vec![100, 200, 300], "at most 3 per episode");
    assert!(all.iter().any(|e| matches!(e, EmergencyEvent::LimitReached { kills } if *kills == MAX_KILLS_PER_EPISODE)));
    let view = rig.emergency.view();
    assert!(view.limit_reached);
    let notices = alerts::emergency_notices(&all, reading(96.0));
    assert!(notices.iter().any(|n| n.title == "Parei de encerrar"));
    // Um episódio novo volta a permitir.
    let next = Classification { episode_started_at_ms: Some(now), ..classification(MemoryState::Emergency, CpuState::Normal) };
    let tree = work(600, "cargo build", "p600", 2.0, 50.0, &[]);
    rig.emergency.follow(&EmergencyInput {
        now_ms: now,
        classification: Some(next),
        reading: reading(96.0),
        trees: Some(&[tree]),
        outside: &[],
        config: &rig.config,
        away_mode: true,
    });
    assert_eq!(rig.control.terminated().last(), Some(&600));
}

// ---------- RULE-14 / BR-02: recusa ----------

#[test]
fn rule_14_br_02_a_refusal_keeps_the_same_target_with_one_more_attempt_only() {
    let mut rig = Rig::new("refusal");
    rig.away = true;
    rig.control.world().denied.insert(200);
    let trees = [cargo(), playwright()];
    let events = rig.tick(T0, emergency_memory(), Some(&trees), 96.0);
    assert!(events.iter().any(|e| matches!(e, EmergencyEvent::Refused { attempt: 1, .. })));
    // Mesmo com o cargo crescendo mais agora, o alvo não muda.
    let mut faster = cargo();
    faster.growth_mb_per_min = 900.0;
    let trees = [faster, playwright()];
    let events = rig.tick(T0 + 2_000, emergency_memory(), Some(&trees), 96.0);
    assert!(events.iter().any(|e| matches!(e, EmergencyEvent::Refused { attempt: 2, target, .. } if target.tree.label == "playwright test")));
    let events = rig.tick(T0 + 4_000, emergency_memory(), Some(&trees), 96.0);
    assert!(events.is_empty(), "no third attempt and no other target");
    assert!(rig.control.terminated().is_empty());
    assert!(rig.emergency.view().refused.unwrap().reason.contains("acesso negado"));
}

// ---------- AC-PG-25: emergência de CPU ----------

fn cpu_emergency() -> Option<Classification> {
    Some(classification(MemoryState::Attention, CpuState::Emergency))
}

/// Uma árvore com um `node` em laço (um thread inteiro, sem disco) e um `rustc` ocupado.
fn looping_tree() -> WorkTree {
    let mut tree = work(700, "npm run dev", "site", 0.6, 0.0, &[(701, "node.exe"), (702, "rustc.exe")]);
    tree.cpu_pct = 45.0;
    tree.is_heavy = false;
    tree.members[1].cpu_pct = 6.2; // 16 threads: um thread inteiro é 6,25% da máquina
    tree.members[2].cpu_pct = 6.2;
    tree
}

#[test]
fn ac_pg_25_cpu_emergency_caps_the_tree_using_most_cpu_at_50_percent_journaled_first() {
    let mut rig = Rig::new("cap");
    let trees = [cargo(), looping_tree()];
    let events = rig.tick(T0, cpu_emergency(), Some(&trees), 70.0);
    assert!(events.iter().any(|e| matches!(e, EmergencyEvent::Capped { tree, .. } if tree.label == "npm run dev")));
    let world = rig.control.world();
    assert_eq!(world.caps.len(), 1);
    assert_eq!(world.caps[0].0.pid, 700);
    assert_eq!(world.caps[0].2, 50);
    assert_eq!(world.unjournaled_caps, 0, "the journal has the cap before the job exists");
    drop(world);
    let caps = journal::read_caps(&rig.dir.join(JOURNAL_FILE));
    assert_eq!(caps.len(), 1);
    assert_eq!(caps[0].job_name, cpu_cap::job_name(ProcessKey { pid: 700, started_at_s: 1_700_000_700 }));
    assert_eq!(rig.emergency.view().cap.unwrap().tree.label, "npm run dev");
}

#[test]
fn ac_pg_25_the_cap_leaves_when_the_cpu_is_out_of_saturation_or_on_desfazer() {
    let mut rig = Rig::new("uncap");
    let trees = [looping_tree()];
    rig.tick(T0, cpu_emergency(), Some(&trees), 70.0);
    let calm = Some(classification(MemoryState::Normal, CpuState::Normal));
    let events = rig.tick(T0 + 61_000, calm, Some(&trees), 60.0);
    assert!(events.iter().any(|e| matches!(e, EmergencyEvent::Uncapped { decided_by: Decider::Rule, .. })));
    assert_eq!(rig.control.world().released.len(), 1);
    assert!(journal::read_caps(&rig.dir.join(JOURNAL_FILE)).is_empty());

    let mut rig = Rig::new("uncap-owner");
    rig.tick(T0, cpu_emergency(), Some(&trees), 70.0);
    let id = looping_tree().id;
    let events = rig.emergency.uncap(&id).unwrap();
    assert!(matches!(&events[0], EmergencyEvent::Uncapped { decided_by: Decider::Owner, .. }));
    let events = rig.tick(T0 + 2_000, cpu_emergency(), Some(&trees), 70.0);
    assert!(!events.iter().any(|e| matches!(e, EmergencyEvent::Capped { .. })), "Desfazer holds for the episode");
}

#[test]
fn ac_pg_25_only_a_runaway_process_is_killed_after_the_same_countdown_never_a_compiler() {
    let mut rig = Rig::new("runaway");
    let trees = [looping_tree()];
    rig.tick(T0, cpu_emergency(), Some(&trees), 70.0);
    // Antes de 10 min em laço, não há alvo.
    let events = rig.tick(T0 + 60_000, cpu_emergency(), Some(&trees), 70.0);
    assert!(started(&events).is_none());
    let at = T0 + RUNAWAY_HOLD_MS;
    let events = rig.tick(at, cpu_emergency(), Some(&trees), 70.0);
    let target = events
        .iter()
        .find_map(|e| match e {
            EmergencyEvent::CountdownStarted { kind: EmergencyKind::Cpu, target, .. } => Some(target.clone()),
            _ => None,
        })
        .expect("countdown on the runaway process");
    assert_eq!(target.process.as_deref(), Some("node"), "rustc is a compiler and never a runaway");
    rig.tick(at + COUNTDOWN_MS, cpu_emergency(), Some(&trees), 70.0);
    assert_eq!(rig.control.terminated(), vec![701], "only the runaway process, not the tree");
}

#[test]
fn ac_pg_25_a_process_reading_or_writing_disk_is_not_a_runaway() {
    let mut rig = Rig::new("disk-io");
    let mut tree = looping_tree();
    tree.members[1].disk_bytes = 4096;
    let trees = [tree];
    rig.tick(T0, cpu_emergency(), Some(&trees), 70.0);
    let events = rig.tick(T0 + RUNAWAY_HOLD_MS + 1, cpu_emergency(), Some(&trees), 70.0);
    assert!(started(&events).is_none());
}

// ---------- AC-PG-17: teto no diário e recuperação ----------

#[test]
fn ac_pg_17_a_crash_with_a_cpu_cap_releases_it_by_name_on_the_next_start() {
    let dir = temp_dir("cap-recover");
    let control = FakeControl::default();
    let key = ProcessKey { pid: 700, started_at_s: 1_700_000_700 };
    let mut journal = ActionJournal::new(&dir);
    journal.record_cap(CapEntry { key, tree_id: "700-1700000700".to_string(), job_name: cpu_cap::job_name(key), capped_at_ms: T0 }).unwrap();
    drop(journal);
    let recovered = journal::recover(&control, &dir);
    assert_eq!(recovered.uncapped.len(), 1);
    assert_eq!(control.world().released, vec![cpu_cap::job_name(key)]);
    assert!(!dir.join(JOURNAL_FILE).exists());
}

#[test]
fn ac_pg_17_a_normal_exit_releases_the_cap_and_the_emergency_stops_acting() {
    let mut rig = Rig::new("cap-exit");
    rig.tick(T0, cpu_emergency(), Some(&[looping_tree()]), 70.0);
    // A saída desfaz pelo diário que a emergência gravou no disco.
    let recovered = journal::recover(&rig.control, &rig.dir);
    assert_eq!(recovered.uncapped.len(), 1);
    rig.halted.store(true, Ordering::SeqCst);
    rig.away = true;
    let events = rig.tick(T0 + 2_000, emergency_memory(), Some(&[cargo(), playwright()]), 96.0);
    assert!(killed(&events).is_none(), "nothing is killed after the app started closing");
}

// ---------- escada esgotada com a memória subindo ----------

#[test]
fn definitions_exhausted_ladder_with_memory_rising_1_point_in_30_s_above_critical_is_an_emergency() {
    let mut rise = RiseTracker::default();
    let t = Thresholds::default();
    assert!(!rise.push(T0, 91.0, t.critical_pct));
    assert!(!rise.push(T0 + 20_000, 91.5, t.critical_pct));
    assert!(rise.push(T0 + 30_000, 92.0, t.critical_pct), "+1 point in 30 s above 90%");
    let mut flat = RiseTracker::default();
    flat.push(T0, 91.0, t.critical_pct);
    assert!(!flat.push(T0 + 30_000, 91.5, t.critical_pct), "+0.5 is not rising");
    let mut dipped = RiseTracker::default();
    dipped.push(T0, 89.0, t.critical_pct);
    dipped.push(T0 + 15_000, 90.5, t.critical_pct);
    assert!(!dipped.push(T0 + 30_000, 91.0, t.critical_pct), "it was below critical in the window");

    let mut classifier = Classifier::default();
    let observe = |c: &mut Classifier, at: u64, exhausted_rising: bool| {
        c.observe(
            &Observation { at_ms: at, memory_pct: 92.0, cpu_pct: Some(40.0), brake_applied: true, ladder_exhausted_rising: exhausted_rising },
            &t,
        )
    };
    assert_eq!(observe(&mut classifier, T0, false).memory, MemoryState::Critical);
    assert_eq!(observe(&mut classifier, T0 + 2_000, true).memory, MemoryState::Emergency);
}

// ---------- o teto real por job object ----------

#[test]
fn ac_pg_25_the_real_job_object_cap_survives_our_handle_and_is_released_by_name() {
    let mut child = std::process::Command::new("cmd").args(["/d", "/c", "ping -n 30 127.0.0.1 >nul"]).spawn().unwrap();
    let pid = child.id();
    let started_at_s = started_at(pid);
    let key = ProcessKey { pid, started_at_s };
    let control = WindowsControl;
    let name = control.cap_cpu(key, &[key], 50).expect("cap on our own child");
    assert_eq!(name, cpu_cap::job_name(key));
    // O handle do app já fechou: o nome vive pelo handle estacionado dentro do processo limitado.
    assert_eq!(cpu_cap::current(&name).unwrap(), Some(50));
    control.release_cap(&name).unwrap();
    assert_eq!(cpu_cap::current(&name).unwrap(), None, "released: no rate control");
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(cpu_cap::current(&name).unwrap(), None, "the job is gone with its process");
    control.release_cap(&name).expect("releasing a job that is gone counts as released");
}

#[test]
fn ac_pg_21_a_wrong_creation_time_never_caps_or_kills_a_real_process() {
    let mut child = std::process::Command::new("cmd").args(["/d", "/c", "ping -n 20 127.0.0.1 >nul"]).spawn().unwrap();
    let pid = child.id();
    let wrong = ProcessKey { pid, started_at_s: started_at(pid) - 3_600 };
    let control = WindowsControl;
    assert_eq!(control.cap_cpu(wrong, &[wrong], 50).unwrap_err().kind, ControlErrorKind::TargetChanged);
    assert_eq!(control.terminate(wrong).unwrap_err().kind, ControlErrorKind::TargetChanged);
    assert!(child.try_wait().unwrap().is_none(), "still running");
    let _ = child.kill();
    let _ = child.wait();
}

/// Horário de criação como o app o lê (segundos desde 1970, pelo `sysinfo`).
fn started_at(pid: u32) -> u64 {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let mut system = System::new().unwrap();
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true, ProcessRefreshKind::nothing());
    system.process(Pid::from_u32(pid)).unwrap().start_time()
}

fn audit_kinds(events: &[EmergencyEvent]) -> Vec<String> {
    let mut trail = AuditTrail::default();
    trail.collect_emergency(events, reading(96.0), false);
    trail.drain().iter().map(|a| format!("{:?}:{}", a.action, a.decided_by)).collect()
}

#[test]
fn rule_08_every_emergency_action_is_audited_with_who_decided() {
    let mut rig = Rig::new("audit");
    let trees = [cargo(), playwright()];
    let mut events = rig.tick(T0, emergency_memory(), Some(&trees), 96.0);
    events.extend(rig.emergency.cancel(T0 + 1_000).unwrap());
    rig.away = true;
    events.extend(rig.tick(T0 + 1_000 + REARM_AFTER_CANCEL_MS, emergency_memory(), Some(&trees), 96.0));
    let kinds = audit_kinds(&events);
    assert_eq!(kinds, vec!["EmergencyCountdown:rule", "EmergencyCancel:owner", "EmergencyKill:rule"]);
}

#[test]
fn ac_pg_21_children_born_during_the_countdown_are_killed_with_the_tree() {
    let mut rig = Rig::new("new-children");
    rig.tick(T0, emergency_memory(), Some(&[cargo(), playwright()]), 96.0);
    let mut grown = playwright();
    grown.members.push(member(202, Some(200), "chrome.exe"));
    let events = rig.tick(T0 + 15_000, emergency_memory(), Some(&[cargo(), grown]), 96.0);
    assert!(killed(&events).is_some());
    assert_eq!(rig.control.terminated(), vec![200, 201, 202], "the root first, then every process of the current reading");
}

// ---------- app-i18n: motivos da emergência no idioma em uso (AC-app-i18n-06) ----------

#[test]
fn ac_app_i18n_06_in_english_emergency_skip_and_disarm_reasons_read_in_english() {
    aioson_os_monitor_lib::i18n::with_language("en", || {
        let mut rig = Rig::new("i18n-passed");
        let trees = [cargo(), playwright()];
        rig.tick(T0, emergency_memory(), Some(&trees), 96.0);
        let events = rig.tick(T0 + 8_000, critical(), Some(&trees), 91.0);
        assert_eq!(skipped(&events).as_deref(), Some("the emergency passed before 15 s"));

        let mut rig = Rig::new("i18n-reading");
        rig.tick(T0, emergency_memory(), Some(&trees), 96.0);
        let events = rig.tick(T0 + 4_000, None, Some(&trees), 0.0);
        assert_eq!(skipped(&events).as_deref(), Some("no memory and CPU reading, the countdown was disarmed"));
        assert_eq!(rig.emergency.kill_now(T0 + 5_000).unwrap_err(), "The countdown is already over.");
        assert_eq!(rig.emergency.cancel(T0 + 5_000).unwrap_err(), "The countdown is already over.");
    });
}
