//! IA conselheira (AC-PG-40 a AC-PG-43, RULE-04, RULE-09): gatilho 30 s depois do freio e uma vez
//! por episódio, retrato só de metadados, cancelamento na emergência, respostas válidas, fora da
//! lista, contra o "nunca tocar", subindo de degrau e com alvo mudado, e "só regras" quando a IA
//! está desligada, sem provedor, com erro ou fora do tempo. O provedor é um executor de CLI falso.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use aioson_os_monitor_lib::ai::selection::Target;
use aioson_os_monitor_lib::ai::provider::{self, AiRunner, CliRunner, ProviderFailure};
use aioson_os_monitor_lib::history::PressureAuditKind;
use aioson_os_monitor_lib::pressure::advice::{self, ADVICE_SCHEMA, AdvisorAction};
use aioson_os_monitor_lib::pressure::advisor::{
    ADVISOR_DELAY_MS, AdviceHands, AdviceOutcome, Advisor, AdvisorInput, AdvisorOutput, AdvisorStatus, AiChoice,
};
use aioson_os_monitor_lib::pressure::alerts::Reading;
use aioson_os_monitor_lib::pressure::classify::{Classification, CpuState, MemoryState};
use aioson_os_monitor_lib::pressure::config::{NeverTouchItem, PressureConfig};
use aioson_os_monitor_lib::pressure::control::ProcessKey;
use aioson_os_monitor_lib::pressure::ladder::{Decider, LadderEvent, TreeRef};
use aioson_os_monitor_lib::pressure::trees::{OriginKind, OutsideGroup, StaleKind, StaleMark, TreeKind, TreeMember, WorkTree};
use aioson_os_monitor_lib::settings::AiProvider;

const GB: u64 = 1 << 30;
const EPISODE: u64 = 1_700_000_000_000;
const BRAKED_AT: u64 = EPISODE + 4_000;

// ---------- o provedor falso ----------

#[derive(Clone)]
enum Reply {
    /// Saída do `claude -p --output-format json` com este JSON estruturado.
    Claude(String),
    Fail(ProviderFailure),
    /// Espera o cancelamento (ou o prazo) e devolve como a CLI real.
    Hang,
}

/// O executor de CLI falso: uma resposta por provedor, as chamadas e os prompts registrados.
#[derive(Default)]
struct FakeCli {
    replies: Mutex<Vec<(AiProvider, Reply)>>,
    calls: Mutex<Vec<(AiProvider, String)>>,
    cancelled: AtomicBool,
    targets: Mutex<Vec<Target>>,
}

impl FakeCli {
    fn with(replies: &[(AiProvider, Reply)]) -> Arc<Self> {
        Arc::new(Self { replies: Mutex::new(replies.to_vec()), ..Self::default() })
    }

    fn calls(&self) -> Vec<(AiProvider, String)> {
        self.calls.lock().unwrap().clone()
    }
}

impl AiRunner for FakeCli {
    fn run(&self, target: &Target, prompt: &str, deadline: Instant, cancel: &AtomicBool) -> Result<String, ProviderFailure> {
        let provider = target.provider;
        self.targets.lock().unwrap().push(target.clone());
        self.calls.lock().unwrap().push((provider, prompt.to_string()));
        let reply = self.replies.lock().unwrap().iter().find(|(p, _)| *p == provider).map(|(_, r)| r.clone());
        match reply {
            None => Err(ProviderFailure::NotInstalled),
            Some(Reply::Claude(structured)) => {
                Ok(format!(r#"{{"type":"result","subtype":"success","is_error":false,"structured_output":{structured},"usage":{{"input_tokens":900,"output_tokens":120}}}}"#))
            }
            Some(Reply::Fail(failure)) => Err(failure),
            Some(Reply::Hang) => loop {
                if cancel.load(Ordering::SeqCst) {
                    self.cancelled.store(true, Ordering::SeqCst);
                    return Err(ProviderFailure::Cancelled);
                }
                if Instant::now() >= deadline {
                    return Err(ProviderFailure::TimedOut);
                }
                thread::sleep(Duration::from_millis(5));
            },
        }
    }
}

// ---------- a escada falsa ----------

/// As mãos da escada: registram o que a IA mandou rodar.
#[derive(Default)]
struct FakeHands {
    done: Vec<(AdvisorAction, String)>,
    refuse: Option<String>,
}

impl FakeHands {
    fn act(&mut self, action: AdvisorAction, tree_id: &str) -> Result<Vec<LadderEvent>, String> {
        if let Some(reason) = &self.refuse {
            return Err(reason.clone());
        }
        self.done.push((action, tree_id.to_string()));
        let tree = TreeRef { id: tree_id.to_string(), label: tree_id.to_string(), project: String::new() };
        Ok(vec![LadderEvent::Braked { tree, decided_by: Decider::Ai, metric: None, threshold_pct: None }])
    }
}

impl AdviceHands for FakeHands {
    fn brake(&mut self, tree_id: &str) -> Result<Vec<LadderEvent>, String> {
        self.act(AdvisorAction::Brake, tree_id)
    }
    fn pause(&mut self, tree_id: &str) -> Result<Vec<LadderEvent>, String> {
        self.act(AdvisorAction::Pause, tree_id)
    }
    fn kill_stale(&mut self, tree_id: &str) -> Result<Vec<LadderEvent>, String> {
        self.act(AdvisorAction::KillStale, tree_id)
    }
}

// ---------- árvores e leituras ----------

fn member(pid: u32, name: &str, cwd: &str) -> TreeMember {
    TreeMember {
        key: ProcessKey { pid, started_at_s: 1_700_000_000 + u64::from(pid) },
        parent_pid: Some(1),
        name: name.to_string(),
        exe: Some(PathBuf::from(format!(r"C:\tools\{name}"))),
        cwd: Some(PathBuf::from(cwd)),
        label: name.trim_end_matches(".exe").to_string(),
        cpu_pct: 0.0,
        disk_bytes: 0,
    }
}

fn tree(root: u32, label: &str, project: &str, memory_gb: f64, heavy: bool) -> WorkTree {
    let cwd = format!(r"C:\dev\{project}");
    let root_name = format!("{}.exe", label.split(' ').next().unwrap());
    WorkTree {
        id: format!("{root}-{}", 1_700_000_000 + u64::from(root)),
        root_pid: root,
        root_started_at_s: 1_700_000_000 + u64::from(root),
        kind: TreeKind::Work,
        label: label.to_string(),
        project: project.to_string(),
        command: format!("{label} --token=ghp_abcdefghijklmnopqrstuvwxyz0123456789"),
        cwd: cwd.clone(),
        processes: vec![format!("{root_name} ×1")],
        process_count: 1,
        memory_bytes: (memory_gb * GB as f64) as u64,
        cpu_pct: 20.0,
        age_secs: 600,
        growth_mb_per_min: 40.0,
        ports: Vec::new(),
        origin: Some("claude · sessão do aioson-play".to_string()),
        origin_kind: Some(OriginKind::Agent),
        guard: None,
        stale: None,
        is_build_or_test: heavy,
        is_heavy: heavy,
        brake: None,
        never_touch: None,
        paused_until_ms: None,
        origin_agent: None,
        origin_cli: None,
        members: vec![member(root, &root_name, &cwd)],
    }
}

fn cargo() -> WorkTree {
    tree(100, "cargo build", "aioson-play", 6.8, true)
}

fn playwright() -> WorkTree {
    tree(200, "playwright test", "aioson-os-monitor", 3.1, true)
}

fn orphan() -> WorkTree {
    let mut t = tree(300, "npm run dev", "site", 0.5, false);
    t.stale = Some(StaleMark { kind: StaleKind::Orphan, reason: "órfão: o processo pai morreu há 2 h".to_string() });
    t
}

fn trees() -> Vec<WorkTree> {
    vec![cargo(), playwright(), orphan()]
}

fn classification(memory: MemoryState) -> Classification {
    Classification { memory, cpu: CpuState::Normal, cpu_high_since_ms: None, episode_started_at_ms: Some(EPISODE) }
}

fn calm() -> Classification {
    Classification { memory: MemoryState::Normal, cpu: CpuState::Normal, cpu_high_since_ms: None, episode_started_at_ms: None }
}

fn choice(fallback: bool) -> AiChoice {
    AiChoice::new(AiProvider::Claude, fallback, Duration::from_secs(5), &Default::default(), &Default::default())
}

struct Scene {
    trees: Vec<WorkTree>,
    outside: Vec<OutsideGroup>,
    config: PressureConfig,
    ai: AiChoice,
    away: bool,
    classification: Option<Classification>,
}

impl Scene {
    fn new() -> Self {
        Self {
            trees: trees(),
            outside: vec![OutsideGroup { name: "vmmemWSL".to_string(), memory_bytes: 6 * GB, count: 1 }],
            config: PressureConfig::default(),
            ai: choice(false),
            away: false,
            classification: Some(classification(MemoryState::Critical)),
        }
    }

    fn input(&self, now_ms: u64) -> AdvisorInput<'_> {
        AdvisorInput {
            now_ms,
            classification: self.classification,
            trees: Some(&self.trees),
            outside: &self.outside,
            reading: Reading { memory_pct: Some(92.4), cpu_pct: Some(61.0) },
            config: &self.config,
            ai: self.ai.clone(),
            away_mode: self.away,
            step1_at_ms: Some(BRAKED_AT),
        }
    }
}

/// Segue leituras até a chamada terminar (o provedor falso responde na hora).
fn settle(advisor: &mut Advisor, scene: &Scene, now_ms: u64, hands: &mut FakeHands) -> AdvisorOutput {
    let mut all = AdvisorOutput::default();
    let limit = Instant::now() + Duration::from_secs(5);
    loop {
        let out = advisor.follow(&scene.input(now_ms), hands);
        all.events.extend(out.events);
        all.audits.extend(out.audits);
        if advisor.view().status != AdvisorStatus::Running || Instant::now() > limit {
            return all;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn due() -> u64 {
    BRAKED_AT + ADVISOR_DELAY_MS
}

fn answer(actions: &str, guides: &str) -> String {
    format!(r#"{{"summary":"O cargo build e o playwright test pesam juntos.","actions":[{actions}],"guides":[{guides}]}}"#)
}

fn action(kind: &str, target: &str) -> String {
    format!(r#"{{"action":"{kind}","target":"{target}","explanation":"Alivia a memória sem perder trabalho."}}"#)
}

/// O id curto do retrato para uma árvore (o maior em memória é `t1`).
fn short_id(scene: &Scene, tree_id: &str) -> String {
    let classification = scene.classification.unwrap();
    let snapshot = advice::snapshot(&scene.trees, &scene.outside, classification, Reading::default(), &scene.config, scene.away);
    snapshot.ids.iter().find(|(_, id)| id.as_str() == tree_id).map(|(short, _)| short.clone()).unwrap()
}

fn kinds(out: &AdvisorOutput) -> Vec<PressureAuditKind> {
    out.audits.iter().map(|a| a.action).collect()
}

// ---------- AC-PG-40: gatilho, uma vez por episódio e retrato ----------

#[test]
fn ac_pg_40_calls_once_per_episode_only_30_s_after_the_brake_and_below_emergency() {
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer("", "")))]);
    let mut advisor = Advisor::new(cli.clone());
    let mut scene = Scene::new();
    let mut hands = FakeHands::default();

    settle(&mut advisor, &scene, due() - 2_000, &mut hands);
    assert!(cli.calls().is_empty(), "29 s depois do freio a IA ainda espera");

    settle(&mut advisor, &scene, due(), &mut hands);
    assert_eq!(cli.calls().len(), 1);
    assert_eq!(advisor.view().status, AdvisorStatus::Done);

    for later in 1..5 {
        settle(&mut advisor, &scene, due() + later * 2_000, &mut hands);
    }
    assert_eq!(cli.calls().len(), 1, "no máximo uma chamada por episódio");

    // O episódio termina e outro começa: uma chamada nova é permitida.
    scene.classification = Some(calm());
    settle(&mut advisor, &scene, due() + 70_000, &mut hands);
    let next = EPISODE + 200_000;
    scene.classification = Some(Classification { episode_started_at_ms: Some(next), ..classification(MemoryState::Critical) });
    let mut later_input = scene.input(next + ADVISOR_DELAY_MS);
    later_input.step1_at_ms = Some(next);
    advisor.follow(&later_input, &mut hands);
    thread::sleep(Duration::from_millis(50));
    assert_eq!(cli.calls().len(), 2);
}

#[test]
fn ac_pg_40_br_08_no_new_call_with_memory_in_emergency() {
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer("", "")))]);
    let mut advisor = Advisor::new(cli.clone());
    let mut scene = Scene::new();
    scene.classification = Some(classification(MemoryState::Emergency));
    settle(&mut advisor, &scene, due() + 10_000, &mut FakeHands::default());
    assert!(cli.calls().is_empty());
}

#[test]
fn ac_pg_40_without_a_good_process_reading_the_advisor_waits() {
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer("", "")))]);
    let mut advisor = Advisor::new(cli.clone());
    let scene = Scene::new();
    let mut input = scene.input(due());
    input.trees = None;
    advisor.follow(&input, &mut FakeHands::default());
    thread::sleep(Duration::from_millis(30));
    assert!(cli.calls().is_empty(), "RULE-13: sem leitura boa dos processos, nada novo");
}

#[test]
fn ac_pg_40_snapshot_is_metadata_only_and_redacted() {
    let mut scene = Scene::new();
    scene.trees[0].label = "cargo build --token=ghp_abcdefghijklmnopqrstuvwxyz0123456789".to_string();
    scene.config.never_touch.push(NeverTouchItem { exe: None, folder: Some(r"C:\dev\aioson-os-monitor".to_string()) });
    let snapshot = advice::snapshot(&scene.trees, &scene.outside, classification(MemoryState::Critical), Reading { memory_pct: Some(92.44), cpu_pct: None }, &scene.config, false);
    let prompt = advice::prompt(&snapshot);
    assert!(!prompt.contains("ghp_abcdefghijklmnopqrstuvwxyz0123456789"), "RULE-09: o token não sai da máquina");
    assert!(prompt.contains("•••"));
    assert!(!prompt.contains("C:") && !prompt.contains("\"cwd\""), "nenhum cwd nem caminho no retrato");
    assert_eq!(snapshot.memory_pct, Some(92.4));
    assert_eq!(snapshot.mode, "present");
    let t1 = &snapshot.trees[0];
    assert_eq!((t1.id.as_str(), t1.project.as_str(), t1.memory_mb), ("t1", "aioson-play", 6963));
    let playwright = snapshot.trees.iter().find(|t| t.project == "aioson-os-monitor").unwrap();
    assert_eq!(playwright.protected.as_deref(), Some("nunca tocar"));
    let orphan = snapshot.trees.iter().find(|t| t.project == "site").unwrap();
    assert_eq!(orphan.stale.as_deref(), Some("órfão: o processo pai morreu há 2 h"));
    assert_eq!(snapshot.outside_play[0].name, "vmmemWSL");
}

#[test]
fn ac_pg_40_the_call_carries_the_snapshot_and_the_closed_schema_without_session() {
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer("", "")))]);
    let mut advisor = Advisor::new(cli.clone());
    let scene = Scene::new();
    settle(&mut advisor, &scene, due(), &mut FakeHands::default());
    let (provider, prompt) = cli.calls()[0].clone();
    assert_eq!(provider, AiProvider::Claude);
    assert!(prompt.contains("\"id\": \"t1\"") && prompt.contains("\"command\": \"cargo build\""));

    // A CLI real recebe o schema da conselheira e nunca grava sessão.
    let args = provider::claude_args(CliRunner::with_schema(ADVICE_SCHEMA).schema);
    assert!(args.contains(&"--no-session-persistence".to_string()));
    assert!(args.windows(2).any(|pair| pair[0] == "--json-schema" && pair[1] == ADVICE_SCHEMA));
    let base = std::env::temp_dir().join(format!("aioson-os-monitor-advisor-schema-{}", std::process::id()));
    let codex = provider::prepare_with_schema(AiProvider::Codex, PathBuf::from("codex.exe"), &base, ADVICE_SCHEMA).unwrap();
    assert!(codex.args.contains(&"--ephemeral".to_string()));
    assert_eq!(std::fs::read_to_string(codex.scratch.join("schema.json")).unwrap(), ADVICE_SCHEMA);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ac_pg_40_br_26_emergency_cancels_the_running_call_and_discards_the_answer() {
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Hang)]);
    let mut advisor = Advisor::new(cli.clone());
    let mut scene = Scene::new();
    let mut hands = FakeHands::default();
    advisor.follow(&scene.input(due()), &mut hands);
    assert_eq!(advisor.view().status, AdvisorStatus::Running);
    let flag = advisor.cancel_flag().expect("a chamada em curso tem o sinal de cancelar");
    // This case exercises an in-flight process. Pre-dispatch cancellation makes zero calls.
    let until = Instant::now() + Duration::from_secs(2);
    while cli.calls().is_empty() && Instant::now() < until {
        thread::yield_now();
    }
    assert_eq!(cli.calls().len(), 1);

    scene.classification = Some(classification(MemoryState::Emergency));
    let out = advisor.follow(&scene.input(due() + 2_000), &mut hands);
    assert!(flag.load(Ordering::SeqCst));
    let view = advisor.view();
    assert_eq!(view.status, AdvisorStatus::Cancelled);
    assert!(view.reason.unwrap().contains("cancelada"));
    assert_eq!(kinds(&out), vec![PressureAuditKind::AiCancelled]);
    let limit = Instant::now() + Duration::from_secs(2);
    while !cli.cancelled.load(Ordering::SeqCst) && Instant::now() < limit {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(cli.cancelled.load(Ordering::SeqCst), "a CLI recebeu o cancelamento");

    // A memória volta ao crítico no mesmo episódio: nenhuma chamada nova, nada aplicado.
    scene.classification = Some(classification(MemoryState::Critical));
    settle(&mut advisor, &scene, due() + 20_000, &mut hands);
    assert_eq!(cli.calls().len(), 1);
    assert!(hands.done.is_empty());
}

// ---------- AC-PG-41: validação e autoridade por modo ----------

#[test]
fn ac_pg_41_present_mode_runs_the_brake_and_turns_pause_and_kill_into_proposals() {
    let scene = Scene::new();
    let (cargo_id, playwright_id, orphan_id) = (cargo().id, playwright().id, orphan().id);
    let actions = [
        action("brake", &short_id(&scene, &playwright_id)),
        action("pause", &short_id(&scene, &playwright_id)),
        action("killStale", &short_id(&scene, &orphan_id)),
    ]
    .join(",");
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer(&actions, "")))]);
    let mut advisor = Advisor::new(cli);
    let mut hands = FakeHands::default();
    let out = settle(&mut advisor, &scene, due(), &mut hands);

    assert_eq!(hands.done, vec![(AdvisorAction::Brake, playwright_id.clone())]);
    assert!(matches!(out.events.as_slice(), [LadderEvent::Braked { decided_by: Decider::Ai, .. }]));
    let view = advisor.view();
    let outcomes: Vec<(Option<AdvisorAction>, AdviceOutcome)> = view.items.iter().map(|i| (i.action, i.outcome)).collect();
    assert_eq!(
        outcomes,
        vec![
            (Some(AdvisorAction::Brake), AdviceOutcome::Executed),
            (Some(AdvisorAction::Pause), AdviceOutcome::Proposed),
            (Some(AdvisorAction::KillStale), AdviceOutcome::Proposed),
        ]
    );
    assert_eq!(view.items[0].explanation, "Alivia a memória sem perder trabalho.");
    assert_eq!(view.items[1].tree.label, "playwright test");
    assert_eq!(kinds(&out), vec![PressureAuditKind::AiCall, PressureAuditKind::AiProposal, PressureAuditKind::AiProposal]);
    assert!(out.audits.iter().all(|a| a.decided_by == "ai"));
    assert_ne!(cargo_id, playwright_id);
}

#[test]
fn ac_pg_41_away_mode_runs_pause_and_kill_without_confirmation() {
    let mut scene = Scene::new();
    scene.away = true;
    let (playwright_id, orphan_id) = (playwright().id, orphan().id);
    let actions = [action("pause", &short_id(&scene, &playwright_id)), action("killStale", &short_id(&scene, &orphan_id))].join(",");
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer(&actions, "")))]);
    let mut advisor = Advisor::new(cli);
    let mut hands = FakeHands::default();
    settle(&mut advisor, &scene, due(), &mut hands);
    assert_eq!(hands.done, vec![(AdvisorAction::Pause, playwright_id), (AdvisorAction::KillStale, orphan_id)]);
    assert!(advisor.view().items.iter().all(|i| i.outcome == AdviceOutcome::Executed));
}

#[test]
fn ac_pg_41_off_list_never_touch_step_climb_and_changed_target_are_discarded_and_logged() {
    let mut scene = Scene::new();
    scene.away = true;
    scene.config.never_touch.push(NeverTouchItem { exe: Some("cargo.exe".to_string()), folder: None });
    let (cargo_id, playwright_id) = (cargo().id, playwright().id);
    let cargo_short = short_id(&scene, &cargo_id);
    let playwright_short = short_id(&scene, &playwright_id);
    let actions = [
        // Fora da lista fechada.
        action("kill", &playwright_short),
        // Contra o "nunca tocar".
        action("pause", &cargo_short),
        // Sobe de degrau: encerrar trabalho ativo é só da emergência.
        action("killStale", &playwright_short),
        // Fora do schema: campo a mais.
        r#"{"action":"brake","target":"t2","explanation":"x","force":true}"#.to_string(),
        // Alvo que não está no retrato.
        action("brake", "t99"),
    ]
    .join(",");
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer(&actions, "")))]);
    let mut advisor = Advisor::new(cli);
    let mut hands = FakeHands::default();
    let out = settle(&mut advisor, &scene, due(), &mut hands);

    assert!(hands.done.is_empty(), "nada descartado roda");
    let view = advisor.view();
    assert_eq!(view.status, AdvisorStatus::Done);
    let reasons: Vec<String> = view.items.iter().map(|i| i.reason.clone().unwrap_or_default()).collect();
    assert!(view.items.iter().all(|i| i.outcome == AdviceOutcome::Discarded));
    assert_eq!(reasons[0], "fora do schema");
    assert_eq!(reasons[1], "fora da lista: \"kill\"");
    assert!(reasons[2].contains("nunca tocar"), "{}", reasons[2]);
    assert!(reasons[3].starts_with("sobe de degrau"), "{}", reasons[3]);
    assert_eq!(reasons[4], "alvo fora do retrato");
    let discarded = out.audits.iter().filter(|a| a.action == PressureAuditKind::AiDiscarded).count();
    assert_eq!(discarded, 5, "cada descarte vai para a auditoria");
}

#[test]
fn ac_pg_41_br_24_a_target_that_reused_its_pid_while_the_ai_thought_is_discarded() {
    let scene = Scene::new();
    let playwright_id = playwright().id;
    let short = short_id(&scene, &playwright_id);
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer(&action("brake", &short), "")))]);
    let mut advisor = Advisor::new(cli);
    let mut hands = FakeHands::default();
    // O retrato sai com o PID 200 de agora; a resposta fica pronta esperando a próxima leitura.
    advisor.follow(&scene.input(due()), &mut hands);
    thread::sleep(Duration::from_millis(50));

    // Na leitura seguinte, o PID 200 é de outro processo (outro horário de criação).
    let mut changed = Scene::new();
    let index = changed.trees.iter().position(|t| t.id == playwright_id).unwrap();
    changed.trees[index].root_started_at_s += 77;
    changed.trees[index].id = format!("200-{}", changed.trees[index].root_started_at_s);
    let out = advisor.follow(&changed.input(due() + 2_000), &mut hands);

    let item = &advisor.view().items[0];
    assert_eq!(item.outcome, AdviceOutcome::Discarded);
    assert_eq!(item.reason.as_deref(), Some("o alvo mudou ou terminou desde o retrato"));
    assert!(kinds(&out).contains(&PressureAuditKind::AiDiscarded));
    assert!(hands.done.is_empty());
}

#[test]
fn ac_pg_41_a_refusal_from_the_ladder_becomes_a_discard_with_the_reason() {
    let scene = Scene::new();
    let short = short_id(&scene, &cargo().id);
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer(&action("brake", &short), "")))]);
    let mut advisor = Advisor::new(cli);
    let mut hands = FakeHands { refuse: Some("o Windows recusou".to_string()), ..FakeHands::default() };
    let out = settle(&mut advisor, &scene, due(), &mut hands);
    assert_eq!(advisor.view().items[0].reason.as_deref(), Some("o Windows recusou"));
    assert!(kinds(&out).contains(&PressureAuditKind::AiDiscarded));
}

// ---------- AC-PG-42: guias ----------

#[test]
fn ac_pg_42_a_configuration_suggestion_becomes_a_guide_and_applies_nothing() {
    let guide = r#"{"title":"Rodar o Playwright com 2 workers","steps":["Abra playwright.config.ts.","Troque workers: 8 por workers: 2."],"gain":"cerca de 3 GB no pico"}"#;
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer("", guide)))]);
    let mut advisor = Advisor::new(cli);
    let scene = Scene::new();
    let mut hands = FakeHands::default();
    let out = settle(&mut advisor, &scene, due(), &mut hands);
    let view = advisor.view();
    assert_eq!(view.guides.len(), 1);
    assert_eq!(view.guides[0].title, "Rodar o Playwright com 2 workers");
    assert_eq!(view.guides[0].steps.len(), 2);
    assert!(hands.done.is_empty() && out.events.is_empty(), "o guia não aplica nada");
}

// ---------- AC-PG-43: só regras ----------

/// As respostas do provedor falso, a escolha de provedor e o motivo esperado.
type FailureCase = (Vec<(AiProvider, Reply)>, AiChoice, &'static str);

#[test]
fn ac_pg_43_switched_off_or_without_provider_shows_rules_only_and_never_calls() {
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer("", "")))]);
    let mut advisor = Advisor::new(cli.clone());
    let mut scene = Scene::new();
    scene.config.ai_advisor = false;
    settle(&mut advisor, &scene, due(), &mut FakeHands::default());
    let view = advisor.view();
    assert_eq!(view.status, AdvisorStatus::Off);
    assert!(view.reason.unwrap().contains("desligada"));

    scene.config.ai_advisor = true;
    scene.ai.targets.clear();
    settle(&mut advisor, &scene, due() + 2_000, &mut FakeHands::default());
    assert_eq!(advisor.view().status, AdvisorStatus::Off);
    assert!(cli.calls().is_empty());
}

#[test]
fn ac_pg_43_switching_off_during_the_call_cancels_it() {
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Hang)]);
    let mut advisor = Advisor::new(cli);
    let mut scene = Scene::new();
    advisor.follow(&scene.input(due()), &mut FakeHands::default());
    let flag = advisor.cancel_flag().unwrap();
    scene.config.ai_advisor = false;
    advisor.follow(&scene.input(due() + 2_000), &mut FakeHands::default());
    assert!(flag.load(Ordering::SeqCst));
    assert_eq!(advisor.view().status, AdvisorStatus::Off);
}

#[test]
fn ac_pg_43_error_timeout_or_bad_schema_fall_back_to_rules_only_with_the_reason() {
    let cases: Vec<FailureCase> = vec![
        (
            vec![(AiProvider::Claude, Reply::Fail(ProviderFailure::Failed("sem login".to_string())))],
            choice(false),
            "O Claude Code falhou (sem login).",
        ),
        (vec![(AiProvider::Claude, Reply::Hang)], AiChoice { timeout: Duration::from_millis(60), ..choice(false) }, "O Claude Code passou de 0 s sem responder."),
        (vec![(AiProvider::Claude, Reply::Claude(r#"{"actions":[]}"#.to_string()))], choice(false), "A resposta do Claude Code não passou no schema."),
        (
            vec![],
            choice(true),
            "O Claude Code não está instalado e o Codex não está instalado.",
        ),
    ];
    for (replies, choice, reason) in cases {
        let cli = FakeCli::with(&replies);
        let mut advisor = Advisor::new(cli);
        let mut scene = Scene::new();
        scene.ai = choice;
        let mut hands = FakeHands::default();
        let out = settle(&mut advisor, &scene, due(), &mut hands);
        let view = advisor.view();
        assert_eq!(view.status, AdvisorStatus::Unavailable, "{reason}");
        assert_eq!(view.reason.as_deref(), Some(reason));
        assert_eq!(kinds(&out), vec![PressureAuditKind::AiCall]);
        assert!(hands.done.is_empty());
    }
}

#[test]
// AC-MS-11 AC-MS-12 AC-MS-15
fn ac_pg_43_the_fallback_provider_answers_when_the_first_fails() {
    let cli = FakeCli::with(&[
        (AiProvider::Claude, Reply::Fail(ProviderFailure::NotInstalled)),
        (AiProvider::Codex, Reply::Fail(ProviderFailure::Failed("x".into()))),
    ]);
    // O Codex responde no formato dele (eventos JSONL).
    let codex_out = format!(
        "{}\n{}\n",
        r#"{"type":"item.completed","item":{"id":"i0","type":"agent_message","text":"{\"summary\":\"ok\",\"actions\":[],\"guides\":[]}"}}"#,
        r#"{"type":"turn.completed","usage":{"input_tokens":10,"cached_input_tokens":0,"output_tokens":5}}"#
    );
    struct CodexOk(Arc<FakeCli>, String);
    impl AiRunner for CodexOk {
        fn run(&self, target: &Target, prompt: &str, deadline: Instant, cancel: &AtomicBool) -> Result<String, ProviderFailure> {
            if target.provider == AiProvider::Codex {
                return Ok(self.1.clone());
            }
            self.0.run(target, prompt, deadline, cancel)
        }
    }
    let mut advisor = Advisor::new(Arc::new(CodexOk(cli, codex_out)));
    let mut scene = Scene::new();
    scene.ai = choice(true);
    settle(&mut advisor, &scene, due(), &mut FakeHands::default());
    let view = advisor.view();
    assert_eq!(view.status, AdvisorStatus::Done);
    assert_eq!(view.provider, Some(AiProvider::Codex));
    assert_eq!(view.summary.as_deref(), Some("ok"));
    assert_eq!(view.reason.as_deref(), Some("O Claude Code não está instalado."));
}

#[test]
fn ac_pg_41_proposals_leave_the_list_when_the_target_ends() {
    let mut scene = Scene::new();
    let orphan_id = orphan().id;
    let short = short_id(&scene, &orphan_id);
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer(&action("killStale", &short), "")))]);
    let mut advisor = Advisor::new(cli);
    settle(&mut advisor, &scene, due(), &mut FakeHands::default());
    assert_eq!(advisor.view().items.len(), 1);
    scene.trees.retain(|t| t.id != orphan_id);
    advisor.follow(&scene.input(due() + 2_000), &mut FakeHands::default());
    assert!(advisor.view().items.is_empty());
}

// ---------- AC-app-i18n-07: a conselheira pede a saída no idioma em uso ----------

#[test]
fn ac_app_i18n_07_the_prompt_asks_the_output_in_the_active_language_by_name_and_tag() {
    use aioson_os_monitor_lib::i18n;
    let scene = Scene::new();
    let snapshot = advice::snapshot(&scene.trees, &scene.outside, classification(MemoryState::Critical), Reading::default(), &scene.config, false);
    let english = i18n::with_language("en", || advice::prompt(&snapshot));
    assert!(english.contains("Cada \"explanation\" diz no idioma English (en), em até 200 caracteres"), "{english}");
    assert!(english.contains("Escreva \"summary\", cada \"explanation\" e os textos de \"guides\" no idioma English (en)."), "{english}");
    assert!(!english.contains("em português"));
    let portuguese = i18n::with_language("pt-BR", || advice::prompt(&snapshot));
    assert!(portuguese.contains("Cada \"explanation\" diz no idioma Português (Brasil) (pt-BR), em até 200 caracteres"));
    assert!(portuguese.contains("no idioma Português (Brasil) (pt-BR)."));
}

#[test]
fn ac_app_i18n_07_the_call_sent_after_switching_to_english_names_english() {
    use aioson_os_monitor_lib::i18n;
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer("", "")))]);
    let mut advisor = Advisor::new(cli.clone());
    let scene = Scene::new();
    i18n::with_language("en", || settle(&mut advisor, &scene, due(), &mut FakeHands::default()));
    let (_, prompt) = cli.calls()[0].clone();
    assert!(prompt.contains("no idioma English (en)"), "{prompt}");
}

#[test]
fn ac_app_i18n_06_advisor_reasons_show_in_english() {
    use aioson_os_monitor_lib::i18n;
    let mut scene = Scene::new();
    scene.config.ai_advisor = false;
    let mut advisor = Advisor::new(FakeCli::with(&[]));
    i18n::with_language("en", || settle(&mut advisor, &scene, due(), &mut FakeHands::default()));
    assert_eq!(advisor.view().reason.as_deref(), Some("AI advisor turned off in the pressure Settings."));

    let scene = Scene::new();
    let t1 = short_id(&scene, &cargo().id);
    let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer(&[action("kill", &t1), action("brake", "t9")].join(","), "")))]);
    let mut advisor = Advisor::new(cli);
    let out = i18n::with_language("en", || settle(&mut advisor, &scene, due(), &mut FakeHands::default()));
    let reasons: Vec<String> = advisor.view().items.iter().map(|i| i.reason.clone().unwrap_or_default()).collect();
    assert_eq!(reasons, vec!["off the list: \"kill\"".to_string(), "target outside the snapshot".to_string()]);
    let call = out.audits.iter().find(|a| a.action == PressureAuditKind::AiCall).unwrap();
    assert!(call.reason.as_deref().unwrap().starts_with("Claude Code answered in "), "{:?}", call.reason);
    assert!(call.reason.as_deref().unwrap().contains(": 2 actions, 0 guides"), "{:?}", call.reason);

    let ctx = advice::JudgeContext { trees: &scene.trees, classification: classification(MemoryState::Critical), config: &scene.config, away_mode: false };
    let verdict = i18n::with_language("en", || advice::judge(AdvisorAction::Brake, None, &ctx));
    assert_eq!(verdict, advice::Verdict::Discard("the target changed or ended since the snapshot".to_string()));
}

#[test] // AC-MS-10 AC-MS-11 AC-MS-12 AC-MS-13 AC-MS-15 AC-MS-16
fn advisor_uses_the_same_eligible_models_and_never_retries_without_the_requested_arguments() {
    use aioson_os_monitor_lib::ai::selection::{Models, Preference};
    use aioson_os_monitor_lib::pressure::advisor::consult;
    use aioson_os_monitor_lib::pressure::settings_service::ai_chain;
    let claude = AiProvider::Claude;
    let codex = AiProvider::Codex;
    for (primary, other) in [(claude, codex), (codex, claude)] {
        for (specific, backup, enabled, count) in [
            (true, false, true, 1), (true, true, true, 2), (false, false, true, 2),
            (false, true, true, 2), (true, true, false, 1),
        ] {
            let select = |provider| {
                let requested = if provider == primary { specific } else { backup };
                if !requested { return Preference::default() }
                let (name, effort) = if provider == claude { ("pressure-a", "low") } else { ("pressure-b", "high") };
                Preference { model: Some(name.into()), effort: Some(effort.into()) }
            };
            let models = Models { claude: select(claude), codex: select(codex) };
            let plan = AiChoice::new(primary, enabled, Duration::from_secs(3), &models, &Default::default());
            let cli = FakeCli::default();
            let result = consult("test", &plan, &cli, &AtomicBool::new(false));
            assert!(result.advice.is_err());
            assert_eq!(cli.calls().len(), count);
            let chain = ai_chain(&plan);
            assert_eq!(chain.contains(if other == claude { "Claude Code" } else { "Codex" }), count == 2);
            for (index, target) in cli.targets.lock().unwrap().iter().enumerate() {
                assert_eq!(target.provider, [primary, other][index]);
                assert_eq!(target.preference, select(target.provider));
            }
        }
    }
}

#[test] // AC-MS-13 AC-MS-15 AC-MS-16
fn disabling_ai_or_ending_the_episode_discards_a_queued_result_before_any_action() {
    for end_episode in [false, true] {
        let mut scene = Scene::new();
        let cli = FakeCli::with(&[(AiProvider::Claude, Reply::Claude(answer("", "")))]);
        let mut advisor = Advisor::new(cli.clone());
        let mut hands = FakeHands::default();
        advisor.follow(&scene.input(due()), &mut hands);
        let cancel = advisor.cancel_flag().unwrap();
        let until = Instant::now() + Duration::from_secs(3);
        while cli.calls().is_empty() && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(cli.calls().len(), 1);
        if end_episode {
            scene.classification = Some(calm());
        } else {
            scene.ai.targets.clear();
        }
        advisor.follow(&scene.input(due() + 2_000), &mut hands);
        let view = advisor.view();
        assert!(cancel.load(Ordering::SeqCst));
        assert_eq!(view.status, if end_episode { AdvisorStatus::Idle } else { AdvisorStatus::Off });
        assert!(view.summary.is_none() && view.provider.is_none() && hands.done.is_empty());
        if !end_episode {
            scene.ai = choice(true);
            advisor.follow(&scene.input(due() + 4_000), &mut hands);
            assert!(advisor.cancel_flag().is_none());
            assert_eq!(cli.calls().len(), 1);
        }
    }
}

#[test] // AC-MS-11 AC-MS-15 AC-MS-16
#[ignore = "Uses the installed Claude and Codex CLIs with synthetic data and no action executor"]
fn selected_model_live_pressure_sequence() {
    use aioson_os_monitor_lib::ai::selection::{Models, Preference};
    use aioson_os_monitor_lib::pressure::advisor::consult;
    let models = Models {
        claude: Preference { model: Some("claude-haiku-5-5".into()), effort: Some("low".into()) },
        codex: Preference { model: Some("gpt-6-luna".into()), effort: Some("high".into()) },
    };
    let choice = AiChoice::new(AiProvider::Claude, true, Duration::from_secs(180), &models, &Default::default());
    let preview = choice.preview();
    assert!(preview[0].command.as_deref().unwrap().contains("--model claude-haiku-5-5 --effort low"));
    let backup = preview[1].command.as_deref().unwrap();
    assert!(backup.contains("--model gpt-6-luna") && backup.contains(r#"model_reasoning_effort="high""#));
    let scene = Scene::new();
    let snapshot = advice::snapshot(&scene.trees, &scene.outside, classification(MemoryState::Critical),
        Reading { memory_pct: Some(92.0), cpu_pct: Some(25.0) }, &scene.config, false);
    let outcome = consult(&advice::prompt(&snapshot), &choice, &CliRunner::with_schema(ADVICE_SCHEMA), &AtomicBool::new(false));
    assert!(outcome.advice.is_ok(), "{:?}", outcome.advice.as_ref().err());
    assert!(outcome.attempts.iter().all(|attempt| attempt.tool_calls == 0));
    assert_eq!(outcome.attempts[0].provider, AiProvider::Claude);
    if let Some(reason) = outcome.switch_reason {
        assert_eq!(outcome.attempts.len(), 2);
        assert_eq!(outcome.provider, Some(AiProvider::Codex));
        assert_eq!(outcome.attempts[1].provider, AiProvider::Codex);
        assert!(reason.contains("Claude Code"));
        println!("Codex answered after Claude Code. Usage limit detected: {}", reason.contains("limite de uso"));
    } else {
        assert_eq!(outcome.attempts.len(), 1);
        assert_eq!(outcome.provider, Some(AiProvider::Claude));
    }
}

#[test] // AC-MS-11 AC-MS-15 AC-MS-16
fn quota_errors_are_translated_without_disclosing_cli_output() {
    use aioson_os_monitor_lib::ai::{response::ResponseError, response_failure_text};
    let error = ResponseError::Cli("You've hit your weekly limit. Private fixture detail".into());
    assert_eq!(response_failure_text(AiProvider::Claude, &error), "o Claude Code atingiu o limite de uso");
    let english = aioson_os_monitor_lib::i18n::with_language("en", || response_failure_text(AiProvider::Claude, &error));
    assert_eq!(english, "Claude Code reached its usage limit");
}
