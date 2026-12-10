//! CAP-auto-clean (AC-PG-44 a AC-PG-47, AC-PG-54): a seleção da RULE-06 sobre uma varredura de
//! fixture, as ferramentas de cache rodando, o portão (análise do cruzamento, IA, pressão, disco no
//! crítico, opção desligada), o lote automático com as exclusões conferidas de novo em cada item, a
//! marca "automático" no Histórico e no diário, e o lote confirmado sem mudança.
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

use aioson_os_monitor_lib::ai::{AiReview, AiStatus, Recommendation, Risk};
use aioson_os_monitor_lib::batch::actions::{ToolCommand, ToolRunner};
use aioson_os_monitor_lib::batch::executor::{self, ExecEnv, SilentBatchObserver};
use aioson_os_monitor_lib::batch::journal::{self, Journal};
use aioson_os_monitor_lib::batch::{BatchOrigin, BatchProposal, ConfirmedBatch, ItemStatus};
use aioson_os_monitor_lib::elevated::{ElevatedOutcome, ElevatedRequest, ElevatedRunner};
use aioson_os_monitor_lib::history;
use aioson_os_monitor_lib::pressure::autoclean::{
    self, Gate, GateInput, ProcessUsage, ReportFacts, SharedTool, USAGE_MAX_AGE_MS,
    WAIT_AI, WAIT_BATCH, WAIT_PRESSURE, WAIT_READING, WAIT_SCAN,
};
use aioson_os_monitor_lib::pressure::classify::{CpuState, MemoryState};
use aioson_os_monitor_lib::pressure::processes::{ProcessInfo, ProcessTable};
use aioson_os_monitor_lib::quarantine::transfer::SystemCopier;
use aioson_os_monitor_lib::scan::catalog::{self, Category};
use aioson_os_monitor_lib::scan::protect::{self, Protector};
use aioson_os_monitor_lib::scan::{ScanReport, apply_protection};
use aioson_os_monitor_lib::settings::AiProvider;
use common::{Fixture, age_tree, at, commit_repo};

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64
}

/// Projeto Node inativo (commit e arquivos de 40 dias) com `node_modules`.
fn idle_node(fx: &Fixture, name: &str) -> PathBuf {
    let root = fx.path(&format!(r"dev\{name}"));
    fx.text(&format!(r"dev\{name}\package.json"), "{}");
    fx.text(&format!(r"dev\{name}\src\index.ts"), "export {};");
    fx.file(&format!(r"dev\{name}\node_modules\a\index.js"), 1000);
    commit_repo(&root, 40);
    age_tree(&root.join("src"), 40);
    age_tree(&root.join("package.json"), 40);
    root.join("node_modules")
}

/// Projeto Rust inativo, sem git, com `target`.
fn idle_rust(fx: &Fixture, name: &str) -> PathBuf {
    let root = fx.path(&format!(r"dev\{name}"));
    fx.text(&format!(r"dev\{name}\Cargo.toml"), "[package]");
    fx.text(&format!(r"dev\{name}\src\main.rs"), "fn main() {}");
    fx.text(&format!(r"dev\{name}\target\CACHEDIR.TAG"), "Signature: 8a477f597d28d172789f06886806bc55");
    fx.file(&format!(r"dev\{name}\target\debug\app.exe"), 2000);
    age_tree(&root.join("src"), 40);
    age_tree(&root.join("Cargo.toml"), 40);
    root.join("target")
}

/// Projeto Node ativo (commit de hoje).
fn active_node(fx: &Fixture, name: &str) -> PathBuf {
    let root = fx.path(&format!(r"dev\{name}"));
    fx.text(&format!(r"dev\{name}\package.json"), "{}");
    fx.file(&format!(r"dev\{name}\node_modules\a\index.js"), 800);
    commit_repo(&root, 0);
    root.join("node_modules")
}

fn id_of(report: &ScanReport, path: &Path) -> String {
    at(report, path).unwrap_or_else(|| panic!("{} is not a candidate", path.display())).id.clone()
}

/// A revisão da IA de um item, como a resposta aplicada pela RULE-02.
fn review(applied: Recommendation) -> AiReview {
    AiReview {
        provider: AiProvider::Claude,
        risk: Risk::Low,
        explanation: "teste".to_string(),
        regenerable: applied == Recommendation::Delete,
        regen_cost: "baixo".to_string(),
        suggested: applied,
        applied,
    }
}

fn set_review(report: &mut ScanReport, path: &Path, applied: Recommendation) {
    let wanted = path.display().to_string();
    let candidate = report.candidates.iter_mut().find(|c| c.path == wanted).unwrap();
    candidate.review = Some(review(applied));
    apply_protection(&mut report.candidates, &[]);
}

fn usage(play_dirs: &[&Path], tools: Vec<SharedTool>, read_at_ms: u64) -> ProcessUsage {
    ProcessUsage {
        read_at_ms,
        play_dirs: play_dirs.iter().map(|dir| protect::normalize(&dir.display().to_string())).collect(),
        tools,
    }
}

/// A máquina com tudo o que a RULE-06 separa: só o `node_modules` do projeto inativo entra.
struct Machine {
    fx: Fixture,
    report: ScanReport,
    idle: PathBuf,
    played: PathBuf,
    active: PathBuf,
    demoted: PathBuf,
    kept: PathBuf,
    release: PathBuf,
    sessions: PathBuf,
    windows_temp: PathBuf,
}

fn machine(name: &str) -> Machine {
    let fx = Fixture::new(name);
    let idle = idle_node(&fx, "idle");
    let played = idle_rust(&fx, "played");
    let active = active_node(&fx, "busy");
    let demoted = idle_node(&fx, "demoted");
    let kept = idle_node(&fx, "kept");
    let release = fx.dir(r"dev\idle\release-artifacts");
    fx.file(r"dev\idle\release-artifacts\setup.exe", 10);
    age_tree(&fx.path(r"dev\idle\release-artifacts"), 40);
    fx.text(r"Users\dev\.codex\sessions\2026\07\01\rollout-a.jsonl", "julho");
    age_tree(&fx.path(r"Users\dev\.codex\sessions\2026\07"), 60);
    fx.file(r"Windows\Temp\a.tmp", 100);
    let mut report = fx.scan();
    set_review(&mut report, &demoted, Recommendation::Quarantine);
    set_review(&mut report, &kept, Recommendation::Keep);
    Machine {
        report,
        idle,
        played,
        active,
        demoted,
        kept,
        release,
        sessions: fx.path(r"Users\dev\.codex\sessions"),
        windows_temp: fx.path(r"Windows\Temp"),
        fx,
    }
}

/// AC-PG-44 (RULE-06, BR-12, BR-13)
#[test]
fn ac_pg_44_only_idle_regenerable_items_reviewed_by_the_ai_and_without_play_processes_leave_alone() {
    let m = machine("auto-select");
    let play_cwd = m.played.parent().unwrap().join("src");
    let selection = autoclean::select(&m.report, &usage(&[&play_cwd], Vec::new(), 0));
    assert_eq!(selection.ids, vec![id_of(&m.report, &m.idle)], "only the idle node_modules is selected");
    // O target do projeto com processo do Play fica na Revisão com o motivo.
    assert_eq!(selection.held.len(), 1);
    assert_eq!(selection.held[0].id, id_of(&m.report, &m.played));
    assert_eq!(selection.held[0].reason, "o projeto tem processo do Play rodando");
    // Nunca entram: projeto ativo, rebaixado e mantido pela IA, protegido, incerto e o que pede elevação.
    for path in [&m.active, &m.demoted, &m.kept, &m.release, &m.sessions, &m.windows_temp] {
        let candidate = at(&m.report, path).unwrap_or_else(|| panic!("{} is not a candidate", path.display()));
        assert!(!autoclean::is_eligible(candidate), "{} must wait for the owner", path.display());
        assert!(!selection.ids.contains(&candidate.id));
    }
    assert_eq!(at(&m.report, &m.demoted).unwrap().category, Category::Uncertain, "the AI demotion turns it uncertain");
}

/// RULE-06 com o catálogo estendido (decisão do dono, 2026-12-08): caches de navegador, editor,
/// gerenciador de pacote e dumps são regeneráveis, mas só saem confirmados na Revisão.
#[test]
fn rule_06_regenerable_items_of_the_extended_catalog_never_leave_alone() {
    let fx = Fixture::new("auto-extended");
    let idle = idle_node(&fx, "idle");
    let local = r"Users\dev\AppData\Local";
    fx.file(&format!(r"{local}\Google\Chrome\User Data\Default\Cache\Cache_Data\data_1"), 4096);
    fx.file(r"Users\dev\AppData\Roaming\Code\Cache\Cache_Data\f_000001", 1000);
    fx.file(&format!(r"{local}\npm-cache\_cacache\index-v5\aa\bb"), 2000);
    fx.file(&format!(r"{local}\CrashDumps\app.exe.1234.dmp"), 3000);
    let report = fx.scan();
    let extended: Vec<_> = report.candidates.iter().filter(|c| extended_rule(c.rule)).collect();
    let mut rules: Vec<_> = extended.iter().map(|c| c.rule).collect();
    rules.sort();
    assert_eq!(rules, vec!["browser-disk-caches", "package-manager-caches", "vscode-family-caches", "windows-crash-dumps"]);
    let selection = autoclean::select(&report, &usage(&[], Vec::new(), 0));
    for candidate in &extended {
        assert_eq!(candidate.category, Category::Regenerable, "{} is regenerable", candidate.rule);
        assert!(!autoclean::is_eligible(candidate), "{} must wait for the owner", candidate.rule);
        assert!(!selection.ids.contains(&candidate.id));
    }
    assert_eq!(selection.ids, vec![id_of(&report, &idle)], "the idle node_modules still leaves alone");
}

fn extended_rule(rule: &str) -> bool {
    aioson_os_monitor_lib::scan::catalog_extended::EXTENDED_RULES.iter().any(|info| info.id == rule)
}

/// AC-PG-44: sem processo do Play no projeto, o target também sai.
#[test]
fn ac_pg_44_a_project_without_play_processes_is_selected() {
    let m = machine("auto-select-free");
    let elsewhere = m.fx.path(r"dev\other");
    let selection = autoclean::select(&m.report, &usage(&[&elsewhere], Vec::new(), 0));
    let mut expected = vec![id_of(&m.report, &m.idle), id_of(&m.report, &m.played)];
    expected.sort();
    let mut got = selection.ids.clone();
    got.sort();
    assert_eq!(got, expected);
    assert!(selection.held.is_empty());
}

fn process(name: &str, exe: &str, cmd: &[&str]) -> ProcessInfo {
    ProcessInfo {
        pid: 1,
        name: name.to_string(),
        exe: Some(PathBuf::from(exe)),
        cmd: cmd.iter().map(|arg| arg.to_string()).collect(),
        ..ProcessInfo::default()
    }
}

/// AC-PG-44: cache compartilhado só sem processo da ferramenta rodando (RULE-06).
#[test]
fn ac_pg_44_a_shared_cache_waits_while_its_tool_runs() {
    let table = ProcessTable {
        processes: vec![
            process("node.exe", r"C:\Program Files\nodejs\node.exe", &["node", r"C:\Users\dev\AppData\Roaming\npm\node_modules\pnpm\bin\pnpm.cjs", "install"]),
            process("rustc.exe", r"C:\Users\dev\.cargo\bin\rustc.exe", &["rustc"]),
            process("chrome.exe", r"C:\Program Files\Google\Chrome\chrome.exe", &["chrome.exe"]),
        ],
        ports: Default::default(),
    };
    let tools = autoclean::running_tools(&table);
    assert_eq!(tools, vec![SharedTool::Pnpm, SharedTool::Cargo]);
    let busy = usage(&[], tools, 0);
    assert_eq!(autoclean::exclusion(catalog::PNPM_STORE, None, &busy).as_deref(), Some("pnpm está rodando"));
    assert_eq!(autoclean::exclusion(catalog::CARGO_REGISTRY, None, &busy).as_deref(), Some("cargo está rodando"));
    assert_eq!(autoclean::exclusion(catalog::PLAYWRIGHT_BROWSERS, None, &busy), None, "Playwright is not running");
    assert_eq!(autoclean::exclusion(catalog::USER_TEMP, None, &busy), None, "temp files are not a tool cache");

    let browser = ProcessTable {
        processes: vec![process("chrome-headless-shell.exe", r"C:\Users\dev\AppData\Local\ms-playwright\chromium-1200\chrome.exe", &["chrome"])],
        ports: Default::default(),
    };
    assert_eq!(autoclean::running_tools(&browser), vec![SharedTool::Playwright]);
    let runner = ProcessTable {
        processes: vec![process("node.exe", r"C:\nodejs\node.exe", &["node", r"C:\dev\app\node_modules\@playwright\test\cli.js", "test"])],
        ports: Default::default(),
    };
    assert_eq!(autoclean::running_tools(&runner), vec![SharedTool::Playwright]);
}

fn calm(since: i64, report_at: i64) -> GateInput {
    GateInput {
        enabled: true,
        pending_since_ms: Some(since),
        report: Some(ReportFacts { started_at_ms: report_at, ai: AiStatus::Done }),
        is_scanning: false,
        is_batch_running: false,
        memory: Some(MemoryState::Normal),
        cpu: Some(CpuState::Normal),
        processes_ok: true,
        disk_below_warning: true,
        disk_critical: false,
    }
}

/// AC-PG-44: depois da análise do cruzamento e da revisão da IA, quando roda.
#[test]
fn ac_pg_44_the_gate_waits_for_the_crossing_scan_and_the_ai_review() {
    assert_eq!(autoclean::gate(&GateInput { pending_since_ms: None, ..calm(0, 0) }), Gate::Idle, "no crossing, nothing runs");
    assert_eq!(autoclean::gate(&calm(1_000, 500)), Gate::Wait(WAIT_SCAN), "a list older than the crossing is not used");
    assert_eq!(autoclean::gate(&GateInput { report: None, ..calm(1_000, 0) }), Gate::Wait(WAIT_SCAN));
    assert_eq!(autoclean::gate(&GateInput { is_scanning: true, ..calm(1_000, 2_000) }), Gate::Wait(WAIT_SCAN));
    let ai_running = GateInput { report: Some(ReportFacts { started_at_ms: 2_000, ai: AiStatus::Pending }), ..calm(1_000, 2_000) };
    assert_eq!(autoclean::gate(&ai_running), Gate::Wait(WAIT_AI));
    for ai in [AiStatus::Done, AiStatus::Off, AiStatus::Unavailable] {
        let ready = GateInput { report: Some(ReportFacts { started_at_ms: 2_000, ai }), ..calm(1_000, 2_000) };
        assert_eq!(autoclean::gate(&ready), Gate::Run, "{ai:?}");
    }
    assert_eq!(autoclean::gate(&GateInput { is_batch_running: true, ..calm(1_000, 2_000) }), Gate::Wait(WAIT_BATCH));
    assert_eq!(autoclean::gate(&GateInput { disk_below_warning: false, ..calm(1_000, 2_000) }), Gate::Dropped);
}

/// AC-PG-46 (BR-11, RULE-13)
#[test]
fn ac_pg_46_memory_or_cpu_above_normal_waits_unless_the_disk_is_critical() {
    for (memory, cpu) in [
        (MemoryState::Attention, CpuState::Normal),
        (MemoryState::Critical, CpuState::Normal),
        (MemoryState::Emergency, CpuState::Normal),
        (MemoryState::Normal, CpuState::Saturated),
    ] {
        let busy = GateInput { memory: Some(memory), cpu: Some(cpu), ..calm(1_000, 2_000) };
        assert_eq!(autoclean::gate(&busy), Gate::Wait(WAIT_PRESSURE), "{memory:?} {cpu:?}");
        assert_eq!(autoclean::gate(&GateInput { disk_critical: true, ..busy }), Gate::Run, "critical disk runs anyway");
    }
    // Sem leitura de memória e CPU, ou dos processos, nada roda (RULE-13), nem com o disco no crítico.
    let no_sample = GateInput { memory: None, cpu: None, disk_critical: true, ..calm(1_000, 2_000) };
    assert_eq!(autoclean::gate(&no_sample), Gate::Wait(WAIT_READING));
    let no_processes = GateInput { processes_ok: false, disk_critical: true, ..calm(1_000, 2_000) };
    assert_eq!(autoclean::gate(&no_processes), Gate::Wait(WAIT_READING));
}

/// AC-PG-47
#[test]
fn ac_pg_47_with_auto_clean_off_the_gate_never_opens() {
    for input in [calm(1_000, 2_000), GateInput { disk_critical: true, ..calm(1_000, 2_000) }] {
        assert_eq!(autoclean::gate(&GateInput { enabled: false, ..input }), Gate::Off);
    }
    assert_eq!(autoclean::guard(catalog::NODE_MODULES, None, false, Some(&usage(&[], Vec::new(), 10)), 10).as_deref(), Some("a limpeza automática foi desligada"));
}

struct NoTools;
impl ToolRunner for NoTools {
    fn run(&self, _command: &ToolCommand) -> Result<(), String> {
        Ok(())
    }
}

/// RULE-11: o lote automático nunca chega a pedir elevação.
struct NoElevation;
impl ElevatedRunner for NoElevation {
    fn run(&self, _request: &ElevatedRequest) -> ElevatedOutcome {
        panic!("the automatic batch never asks for elevation");
    }
}

struct Harness {
    data_dir: PathBuf,
    protector: Protector,
    user_paths: Vec<String>,
    cancel: AtomicBool,
}

impl Harness {
    fn new(fx: &Fixture) -> Self {
        let locations = fx.locations();
        Self {
            data_dir: fx.path("appdata"),
            protector: Protector::new(&locations.claude_home, &locations.codex_home, &[]),
            user_paths: Vec::new(),
            cancel: AtomicBool::new(false),
        }
    }

    fn env(&self) -> ExecEnv<'_> {
        ExecEnv {
            data_dir: &self.data_dir,
            protector: &self.protector,
            user_paths: &self.user_paths,
            clock: &now_ms,
            free_space: &|| None,
            cancel: &self.cancel,
            tools: &NoTools,
            elevation: &NoElevation,
            copier: &SystemCopier,
            dest_free_space: &|_| None,
        }
    }
}

/// AC-PG-45 (RULE-13): um processo do Play que aparece no projeto depois da seleção segura o item
/// na hora de sair; o resto sai e o lote fica "automático" no Histórico e na auditoria.
#[test]
fn ac_pg_45_exclusions_are_checked_again_per_item_and_the_batch_is_automatic_in_the_history() {
    let fx = Fixture::new("auto-run");
    let first = idle_node(&fx, "first");
    let second = idle_rust(&fx, "second");
    let report = fx.scan();
    let selection = autoclean::select(&report, &usage(&[], Vec::new(), 0));
    assert_eq!(selection.ids.len(), 2);
    let batch = ConfirmedBatch::automatic(&report, &selection.ids, fx.quarantine_target(), now_ms()).unwrap();
    assert_eq!(batch.origin(), BatchOrigin::Automatic);

    // Na hora de sair, um processo do Play já trabalha em `second`.
    let at_exec = usage(&[&second.parent().unwrap().join("src")], Vec::new(), 1_000);
    let guard = |item: &aioson_os_monitor_lib::batch::BatchItem| {
        autoclean::guard(&item.rule, item.project_root.as_deref(), true, Some(&at_exec), 1_000)
    };
    let h = Harness::new(&fx);
    let view = executor::run_guarded(batch, &h.env(), &guard, &mut SilentBatchObserver);

    assert_eq!(view.origin, BatchOrigin::Automatic);
    let by_path = |path: &Path| view.items.iter().find(|i| i.path == path.display().to_string()).unwrap().clone();
    assert_eq!(by_path(&first).status, ItemStatus::Done);
    assert!(!first.exists(), "the free regenerable item left");
    let held = by_path(&second);
    assert_eq!(held.status, ItemStatus::Skipped);
    assert_eq!(held.reason.as_deref(), Some("o projeto tem processo do Play rodando"));
    assert!(second.join(r"debug\app.exe").exists(), "the item with a Play process stays");

    let batches = history::read_batches(&h.data_dir);
    assert_eq!(batches[0].id, view.id);
    assert_eq!(batches[0].origin, BatchOrigin::Automatic, "the history marks the batch as automatic");
    let audit = fs::read_to_string(h.data_dir.join(history::AUDIT_FILE)).unwrap();
    assert!(audit.lines().any(|line| line.contains("\"kind\":\"batch-confirmed\"") && line.contains("\"origin\":\"automatic\"")), "{audit}");
}

/// AC-PG-45 (RULE-13): sem leitura recente dos processos, nenhum item sai.
#[test]
fn ac_pg_45_without_a_recent_process_reading_no_item_leaves() {
    let fresh = usage(&[], Vec::new(), 10_000);
    assert_eq!(autoclean::guard(catalog::NODE_MODULES, None, true, Some(&fresh), 10_000 + USAGE_MAX_AGE_MS), None);
    assert_eq!(
        autoclean::guard(catalog::NODE_MODULES, None, true, Some(&fresh), 10_001 + USAGE_MAX_AGE_MS).as_deref(),
        Some("não deu para conferir os processos agora")
    );
    assert_eq!(autoclean::guard(catalog::NODE_MODULES, None, true, None, 0).as_deref(), Some("não deu para conferir os processos agora"));
}

/// AC-PG-54 (RULE-06): o lote automático tem caminho próprio, só com regenerável sem elevação; o
/// confirmado continua saindo só do modal e fica "manual".
#[test]
fn ac_pg_54_the_automatic_batch_refuses_anything_but_free_regenerable_and_the_confirmed_batch_is_unchanged() {
    let m = machine("auto-refuse");
    for path in [&m.demoted, &m.sessions, &m.windows_temp, &m.release] {
        let id = id_of(&m.report, path);
        let refused = ConfirmedBatch::automatic(&m.report, &[id], m.fx.quarantine_target(), now_ms()).unwrap_err();
        assert!(refused.contains("não entra na limpeza automática"), "{}: {refused}", path.display());
    }
    let proposal = BatchProposal::from_report(&m.report, &[id_of(&m.report, &m.idle)], m.fx.quarantine_target()).unwrap();
    let shown = proposal.view().id;
    let confirmed = proposal.confirm(&shown, now_ms()).unwrap();
    assert_eq!(confirmed.origin(), BatchOrigin::Manual);
}

/// AC-PG-45: um lote automático interrompido continua automático ao ser retomado; linhas antigas
/// do Histórico, sem origem, leem como manuais.
#[test]
fn ac_pg_45_an_interrupted_automatic_batch_keeps_its_origin_and_old_history_lines_read_as_manual() {
    let fx = Fixture::new("auto-recover");
    let node = idle_node(&fx, "idle");
    let report = fx.scan();
    let batch = ConfirmedBatch::automatic(&report, &[id_of(&report, &node)], fx.quarantine_target(), now_ms()).unwrap();
    let h = Harness::new(&fx);
    drop(Journal::start(&h.data_dir, &batch, None).unwrap());
    let state = journal::read(&h.data_dir).expect("journal left behind");
    assert_eq!(state.origin, BatchOrigin::Automatic);
    let view = executor::recover(state, &h.env(), &mut SilentBatchObserver).expect("interrupted batch");
    assert_eq!(view.origin, BatchOrigin::Automatic);
    assert_eq!(history::read_batches(&h.data_dir)[0].origin, BatchOrigin::Automatic);

    let line = serde_json::to_value(&view).unwrap();
    let mut old = line.as_object().unwrap().clone();
    old.remove("origin");
    let parsed: aioson_os_monitor_lib::batch::BatchView = serde_json::from_value(serde_json::Value::Object(old)).unwrap();
    assert_eq!(parsed.origin, BatchOrigin::Manual);
}

/// AC-app-i18n-06: os motivos da limpeza automática saem no idioma em uso.
#[test]
fn ac_app_i18n_06_auto_clean_reasons_show_in_english() {
    use aioson_os_monitor_lib::i18n;
    let busy = usage(&[], vec![SharedTool::Pnpm], 0);
    let english = i18n::with_language("en", || autoclean::exclusion(catalog::PNPM_STORE, None, &busy));
    assert_eq!(english.as_deref(), Some("pnpm is running"));
    let off = i18n::with_language("en", || autoclean::guard(catalog::NODE_MODULES, None, false, None, 0));
    assert_eq!(off.as_deref(), Some("automatic cleanup was turned off"));
    let stale = i18n::with_language("en", || autoclean::guard(catalog::NODE_MODULES, None, true, None, 0));
    assert_eq!(stale.as_deref(), Some("could not check the processes right now"));
    assert_eq!(i18n::with_language("en", || i18n::t(WAIT_PRESSURE)), "waiting for memory and CPU pressure to pass");
    assert_eq!(i18n::with_language("pt-BR", || i18n::t(WAIT_PRESSURE)), "esperando a pressão de memória e CPU passar");
}
