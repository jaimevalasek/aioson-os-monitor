//! CAP-execution: lote só com confirmação (AC-24), revalidação (AC-26), junções (AC-12), arquivo em
//! uso (AC-30), cancelamento (AC-31), retomada pelo diário (AC-32), Histórico e auditoria (AC-33),
//! trava de operação (AC-54), elevação (AC-55) e ordem do `pnpm store prune` (AC-27), sobre árvores de fixture.
mod common;

use std::cell::RefCell;
use std::fs::{self, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use aioson_os_monitor_lib::app_state::AppState;
use aioson_os_monitor_lib::batch::actions::{ToolCommand, ToolRunner};
use aioson_os_monitor_lib::batch::executor::{self, BatchObserver, ExecEnv, SilentBatchObserver};
use aioson_os_monitor_lib::batch::journal::{self, Journal};
use aioson_os_monitor_lib::batch::{BatchProposal, BatchStatus, BatchView, ItemAction, ItemStatus, ItemStep};
use aioson_os_monitor_lib::elevated::{self, ElevatedOutcome, ElevatedRequest, ElevatedRunner};
use aioson_os_monitor_lib::history;
use aioson_os_monitor_lib::i18n;
use aioson_os_monitor_lib::quarantine::QuarantineTarget;
use aioson_os_monitor_lib::quarantine::transfer::SystemCopier;
use aioson_os_monitor_lib::scan::ScanReport;
use aioson_os_monitor_lib::scan::catalog;
use aioson_os_monitor_lib::scan::protect::Protector;
use aioson_os_monitor_lib::settings::{LoadedSettings, Settings};
use common::{Fixture, age_tree, at, commit_repo, git, junction};

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64
}

/// Projeto inativo (commit e arquivos de 40 dias) com `node_modules`.
fn idle_project(fx: &Fixture, name: &str) -> PathBuf {
    let root = fx.path(&format!(r"dev\{name}"));
    fx.text(&format!(r"dev\{name}\package.json"), "{}");
    fx.text(&format!(r"dev\{name}\src\index.ts"), "export {};");
    fx.file(&format!(r"dev\{name}\node_modules\a\index.js"), 1000);
    fx.file(&format!(r"dev\{name}\node_modules\b\index.js"), 500);
    commit_repo(&root, 40);
    age_tree(&root.join("src"), 40);
    age_tree(&root.join("package.json"), 40);
    root.join("node_modules")
}

/// Projeto Rust inativo, sem git, com `target`.
fn rust_project(fx: &Fixture, name: &str) -> PathBuf {
    let root = fx.path(&format!(r"dev\{name}"));
    fx.text(&format!(r"dev\{name}\Cargo.toml"), "[package]");
    fx.text(&format!(r"dev\{name}\src\main.rs"), "fn main() {}");
    fx.text(&format!(r"dev\{name}\target\CACHEDIR.TAG"), "Signature: 8a477f597d28d172789f06886806bc55");
    fx.file(&format!(r"dev\{name}\target\debug\app.exe"), 2000);
    age_tree(&root.join("src"), 40);
    age_tree(&root.join("Cargo.toml"), 40);
    root.join("target")
}

fn id_of(report: &ScanReport, path: &Path) -> String {
    at(report, path).unwrap_or_else(|| panic!("{} is not a candidate", path.display())).id.clone()
}

/// Comandos de ferramenta registrados, com o estado do disco no momento de cada um.
#[derive(Default)]
struct RecordingTools {
    calls: RefCell<Vec<ToolCommand>>,
    watched: Option<PathBuf>,
    watched_existed: RefCell<Vec<bool>>,
}

impl ToolRunner for RecordingTools {
    fn run(&self, command: &ToolCommand) -> Result<(), String> {
        self.calls.borrow_mut().push(command.clone());
        if let Some(path) = &self.watched {
            self.watched_existed.borrow_mut().push(path.exists());
        }
        Ok(())
    }
}

/// UAC simulado: recusa ou executa o pedido como o processo elevado faria, na pasta Windows da fixture.
struct FakeElevation {
    refuse: bool,
    windows_dir: PathBuf,
    requests: RefCell<Vec<ElevatedRequest>>,
}

impl ElevatedRunner for FakeElevation {
    fn run(&self, request: &ElevatedRequest) -> ElevatedOutcome {
        self.requests.borrow_mut().push(request.clone());
        if self.refuse {
            return ElevatedOutcome::Refused;
        }
        let result = elevated::execute(request, &self.windows_dir);
        match result.error {
            Some(error) => ElevatedOutcome::Failed(error),
            None => ElevatedOutcome::Done(result.entries),
        }
    }
}

/// Ambiente de execução sobre a fixture.
struct Harness {
    data_dir: PathBuf,
    protector: Protector,
    user_paths: Vec<String>,
    cancel: AtomicBool,
    tools: RecordingTools,
    elevation: FakeElevation,
    quarantine: QuarantineTarget,
}

impl Harness {
    fn new(fx: &Fixture) -> Self {
        let locations = fx.locations();
        Self {
            data_dir: fx.path("appdata"),
            protector: Protector::new(&locations.claude_home, &locations.codex_home, &[]),
            user_paths: Vec::new(),
            cancel: AtomicBool::new(false),
            tools: RecordingTools::default(),
            elevation: FakeElevation { refuse: false, windows_dir: fx.path("Windows"), requests: RefCell::new(Vec::new()) },
            quarantine: fx.quarantine_target(),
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
            tools: &self.tools,
            elevation: &self.elevation,
            copier: &SystemCopier,
            dest_free_space: &|_| None,
        }
    }

    fn run_with(&self, report: &ScanReport, ids: &[String], observer: &mut dyn BatchObserver) -> BatchView {
        let proposal = BatchProposal::from_report(report, ids, self.quarantine.clone()).unwrap();
        let shown = proposal.view();
        let batch = proposal.confirm(&shown.id, now_ms()).unwrap();
        executor::run(batch, &self.env(), observer)
    }

    fn run(&self, report: &ScanReport, ids: &[String]) -> BatchView {
        self.run_with(report, ids, &mut SilentBatchObserver)
    }
}

fn item<'a>(view: &'a BatchView, path: &Path) -> &'a aioson_os_monitor_lib::batch::ItemView {
    let wanted = path.display().to_string();
    view.items.iter().find(|i| i.path == wanted).unwrap_or_else(|| panic!("{wanted} is not in the batch"))
}

/// AC-24
#[test]
fn ac24_batch_comes_only_from_the_report_and_the_proposal_shown_in_the_modal() {
    let fx = Fixture::new("batch-confirm");
    let node = idle_project(&fx, "idle");
    fx.file(r"dev\idle\release-artifacts\setup.exe", 10);
    let report = fx.scan();
    let id = id_of(&report, &node);
    let protected_id = id_of(&report, &fx.path(r"dev\idle\release-artifacts"));

    assert!(BatchProposal::from_report(&report, &[], fx.quarantine_target()).is_err(), "an empty selection is refused");
    assert!(BatchProposal::from_report(&report, &["not-in-report".to_string()], fx.quarantine_target()).is_err());
    let refused = BatchProposal::from_report(&report, &[id.clone(), protected_id], fx.quarantine_target()).unwrap_err();
    assert!(refused.contains("protegido"), "{refused}");

    let shown = BatchProposal::from_report(&report, std::slice::from_ref(&id), fx.quarantine_target()).unwrap();
    let other = BatchProposal::from_report(&report, std::slice::from_ref(&id), fx.quarantine_target()).unwrap();
    assert_ne!(shown.id(), other.id());
    assert!(shown.clone().confirm(other.id(), now_ms()).is_err(), "a batch is never confirmed with another proposal id");
    let view = shown.view();
    assert_eq!(view.items.len(), 1);
    assert_eq!(view.delete_count, 1);
    let batch = shown.confirm(&view.id, now_ms()).unwrap();
    assert_eq!(batch.items()[0].entries, vec![node.clone()], "only the scan entries enter the batch");
    assert!(node.exists(), "building and confirming a proposal touches nothing");
}

/// AC-24: a proposta descartada no modal ("Cancelar") não pode mais ser confirmada.
#[test]
fn ac24_cancelled_modal_leaves_no_proposal_to_confirm() {
    let fx = Fixture::new("batch-discard");
    let node = idle_project(&fx, "idle");
    let report = fx.scan();
    let state = AppState::new(fx.path("appdata"), LoadedSettings { settings: Settings::default(), warning: None });
    let proposal = BatchProposal::from_report(&report, &[id_of(&report, &node)], fx.quarantine_target()).unwrap();
    let id = proposal.id().to_string();
    state.set_proposal(proposal);
    state.discard_proposal(&id);
    assert!(state.take_proposal().is_none());
    assert!(node.exists());
}

/// AC-54 (RULE-15)
#[test]
fn ac54_scan_and_batch_never_run_together_and_the_shown_list_survives_a_new_scan() {
    let fx = Fixture::new("batch-lock");
    idle_project(&fx, "idle");
    let state = AppState::new(fx.path("appdata"), LoadedSettings { settings: Settings::default(), warning: None });

    state.begin_batch().unwrap();
    assert_eq!(state.begin_scan().unwrap_err(), "Uma limpeza está em andamento. Analise de novo quando ela terminar.");
    assert_eq!(state.check_can_start_batch().unwrap_err(), "Outra limpeza já está em andamento.");
    assert_eq!(state.begin_batch().unwrap_err(), "Outra limpeza já está em andamento.");
    state.end_batch();

    state.begin_scan().unwrap();
    assert_eq!(state.begin_batch().unwrap_err(), "Uma análise está em andamento. Confirme o lote quando ela terminar.");
    let first = fx.scan();
    state.finish_scan(first.clone());

    state.begin_scan().unwrap();
    let mut second = fx.scan();
    second.started_at_ms = first.started_at_ms + 1;
    state.finish_scan(second.clone());
    assert!(state.report_by_started_at(first.started_at_ms).is_some(), "the list on screen stays available");
    assert!(state.report_by_started_at(second.started_at_ms).is_some());
    state.begin_batch().unwrap();
}

/// AC-25 AC-27: itens regeneráveis saem de vez; o resto da fixture fica.
#[test]
fn ac27_regenerable_items_are_deleted_and_nothing_else_is_touched() {
    let fx = Fixture::new("batch-delete");
    let node = idle_project(&fx, "idle");
    let target = rust_project(&fx, "rusty");
    let busy = fx.file(r"dev\busy\node_modules\x.js", 10);
    fx.text(r"dev\busy\package.json", "{}");
    let report = fx.scan();
    let h = Harness::new(&fx);

    let view = h.run(&report, &[id_of(&report, &node), id_of(&report, &target)]);
    assert_eq!(view.status, BatchStatus::Done);
    assert!(view.items.iter().all(|i| i.status == ItemStatus::Done), "{:?}", view.items);
    assert!(!node.exists() && !target.exists());
    assert!(fx.path(r"dev\idle\package.json").exists() && fx.path(r"dev\rusty\Cargo.toml").exists());
    assert!(busy.exists(), "an item outside the batch is never touched");
}

/// AC-26
#[test]
fn ac26_project_that_became_active_after_the_scan_is_skipped() {
    let fx = Fixture::new("batch-active");
    let node = idle_project(&fx, "idle");
    let report = fx.scan();
    git(&fx.path(r"dev\idle"), &["commit", "-q", "--allow-empty", "-m", "again"], 0);
    let h = Harness::new(&fx);

    let view = h.run(&report, &[id_of(&report, &node)]);
    let skipped = item(&view, &node);
    assert_eq!(skipped.status, ItemStatus::Skipped);
    assert_eq!(skipped.reason.as_deref(), Some("o projeto ficou ativo"));
    assert!(node.join(r"a\index.js").exists());
}

/// AC-26, RULE-03: um projeto sem repositório próprio dentro de outro repositório (com commit de
/// hoje) continua inativo na hora de agir, como na varredura.
#[test]
fn ac26_a_project_without_its_own_repo_does_not_take_the_enclosing_repo_commit_date() {
    let fx = Fixture::new("batch-enclosing-repo");
    let target = rust_project(&fx, "rusty");
    // O repositório de fora fica acima da raiz da varredura, como `test-results` dentro deste repositório.
    commit_repo(&fx.base, 0);
    let report = fx.scan();
    assert!(!at(&report, &target).unwrap().is_active, "the scan reads the project as idle");
    let h = Harness::new(&fx);

    let view = h.run(&report, &[id_of(&report, &target)]);
    assert_eq!(item(&view, &target).status, ItemStatus::Done, "{:?}", item(&view, &target).reason);
    assert!(!target.exists());
}

/// AC-26
#[test]
fn ac26_folder_changed_since_the_scan_is_skipped_and_the_rest_of_the_batch_runs() {
    let fx = Fixture::new("batch-changed");
    let node = idle_project(&fx, "idle");
    let target = rust_project(&fx, "rusty");
    let report = fx.scan();
    fx.file(r"dev\rusty\target\debug\new.o", 10);
    let h = Harness::new(&fx);

    let view = h.run(&report, &[id_of(&report, &node), id_of(&report, &target)]);
    assert_eq!(item(&view, &target).status, ItemStatus::Skipped);
    assert_eq!(item(&view, &target).reason.as_deref(), Some("mudou desde a varredura"));
    assert!(target.join(r"debug\app.exe").exists() && target.join(r"debug\new.o").exists());
    assert_eq!(item(&view, &node).status, ItemStatus::Done);
    assert!(!node.exists());
}

/// AC-26: num item com várias entradas, só a que mudou fica; nenhuma entrada nova entra no lote.
#[test]
fn ac26_aggregated_item_leaves_changed_entries_and_never_takes_new_ones() {
    let fx = Fixture::new("batch-temp");
    let temp = fx.path(r"Users\dev\AppData\Local\Temp");
    let old_file = fx.file(r"Users\dev\AppData\Local\Temp\old.log", 100);
    let old_dir = fx.file(r"Users\dev\AppData\Local\Temp\old-dir\x.bin", 100);
    age_tree(&old_file, 10);
    age_tree(old_dir.parent().unwrap(), 10);
    let report = fx.scan();
    let candidate = report.candidates.iter().find(|c| c.rule == catalog::USER_TEMP).expect("user-temp candidate");
    let id = candidate.id.clone();
    fx.file(r"Users\dev\AppData\Local\Temp\old-dir\touched.txt", 5);
    let newcomer = fx.file(r"Users\dev\AppData\Local\Temp\newer.log", 5);
    age_tree(&newcomer, 10);
    let h = Harness::new(&fx);

    let view = h.run(&report, &[id]);
    let done = item(&view, &temp);
    assert_eq!(done.status, ItemStatus::Done);
    assert!(done.reason.as_deref().is_some_and(|r| r.contains("1 de 2 entradas ficaram")), "{:?}", done.reason);
    assert!(!old_file.exists());
    assert!(old_dir.exists(), "the entry that changed after the scan stays");
    assert!(newcomer.exists(), "an entry that appeared after the scan never enters the batch");
}

/// AC-12 (RULE-11)
#[test]
fn ac12_deleting_a_folder_with_a_junction_removes_the_link_and_keeps_the_target() {
    let fx = Fixture::new("batch-junction");
    let node = idle_project(&fx, "idle");
    let outside = fx.file(r"shared\store\big.bin", 5000);
    junction(&node.join("linked"), outside.parent().unwrap());
    let report = fx.scan();
    let h = Harness::new(&fx);

    let view = h.run(&report, &[id_of(&report, &node)]);
    assert_eq!(item(&view, &node).status, ItemStatus::Done, "{:?}", view.items);
    assert!(!node.exists());
    assert!(outside.is_file(), "the junction target is intact");
}

/// AC-30
#[test]
fn ac30_file_in_use_fails_only_its_item_and_the_batch_goes_on() {
    let fx = Fixture::new("batch-locked");
    let node = idle_project(&fx, "idle");
    let target = rust_project(&fx, "rusty");
    let report = fx.scan();
    let held = OpenOptions::new().read(true).write(true).share_mode(0).open(target.join(r"debug\app.exe")).unwrap();
    let h = Harness::new(&fx);

    let view = h.run(&report, &[id_of(&report, &target), id_of(&report, &node)]);
    drop(held);
    let failed = item(&view, &target);
    assert_eq!(failed.status, ItemStatus::Failed);
    assert!(failed.reason.as_deref().is_some_and(|r| r.starts_with("arquivo em uso: ")), "{:?}", failed.reason);
    assert!(target.join(r"debug\app.exe").exists());
    assert_eq!(item(&view, &node).status, ItemStatus::Done);
    assert!(!node.exists());
    assert_eq!(view.status, BatchStatus::Done);
}

/// Cancela quando o primeiro item termina.
struct CancelAfterFirst<'a> {
    cancel: &'a AtomicBool,
}

impl BatchObserver for CancelAfterFirst<'_> {
    fn changed(&mut self, view: &BatchView) {
        if view.items.iter().any(|i| i.status == ItemStatus::Done) {
            self.cancel.store(true, Ordering::SeqCst);
        }
    }
}

/// AC-31
#[test]
fn ac31_cancel_finishes_the_current_item_and_leaves_the_rest_not_processed() {
    let fx = Fixture::new("batch-cancel");
    let first = idle_project(&fx, "first");
    let second = idle_project(&fx, "second");
    let third = rust_project(&fx, "third");
    let report = fx.scan();
    let h = Harness::new(&fx);
    let ids = [id_of(&report, &first), id_of(&report, &second), id_of(&report, &third)];

    let view = h.run_with(&report, &ids, &mut CancelAfterFirst { cancel: &h.cancel });
    assert_eq!(view.status, BatchStatus::Cancelled);
    assert_eq!(view.items[0].status, ItemStatus::Done);
    for later in &view.items[1..] {
        assert_eq!(later.status, ItemStatus::NotProcessed);
        assert_eq!(later.reason.as_deref(), Some("cancelado"));
    }
    assert_eq!(view.items.iter().filter(|i| Path::new(&i.path).exists()).count(), 2, "nothing beyond the current item changes");
}

/// AC-32
#[test]
fn ac32_interrupted_batch_is_resumed_from_the_journal_on_the_next_start() {
    let fx = Fixture::new("batch-recover");
    let node = idle_project(&fx, "idle");
    let target = rust_project(&fx, "rusty");
    let report = fx.scan();
    let h = Harness::new(&fx);
    let proposal = BatchProposal::from_report(&report, &[id_of(&report, &node), id_of(&report, &target)], fx.quarantine_target()).unwrap();
    let id = proposal.id().to_string();
    let batch = proposal.confirm(&id, now_ms()).unwrap();
    // O app fecha no meio do primeiro item, com parte dele já apagada.
    let mut journal = Journal::start(&h.data_dir, &batch, None).unwrap();
    journal.step(0, ItemStep::Revalidating, now_ms()).unwrap();
    journal.step(0, ItemStep::Deleting, now_ms()).unwrap();
    fs::remove_file(node.join(r"a\index.js")).unwrap();
    drop(journal);

    let state = journal::read(&h.data_dir).expect("journal left behind");
    assert_eq!(state.in_progress, Some((0, ItemStep::Deleting)));
    let view = executor::recover(state, &h.env(), &mut SilentBatchObserver).expect("interrupted batch");
    assert_eq!(view.status, BatchStatus::Interrupted);
    assert!(view.interrupted_at_ms.is_some());
    assert!(view.recovery.as_deref().is_some_and(|r| r.contains("apagava")), "{:?}", view.recovery);
    assert_eq!(item(&view, &node).status, ItemStatus::Done);
    assert!(!node.exists(), "the confirmed item in progress is finished");
    let untouched = item(&view, &target);
    assert_eq!(untouched.status, ItemStatus::NotProcessed);
    assert_eq!(untouched.reason.as_deref(), Some("o app fechou antes deste item; ele só roda num novo lote confirmado"));
    assert!(target.join(r"debug\app.exe").exists(), "items that had not started stay in place");
    assert!(!journal::journal_path(&h.data_dir).exists());
    assert_eq!(history::read_batches(&h.data_dir)[0].id, id);
}

/// AC-32: interrompido ainda na conferência, nada daquele item tinha sido apagado.
#[test]
fn ac32_item_interrupted_while_being_checked_is_not_processed() {
    let fx = Fixture::new("batch-recover-check");
    let node = idle_project(&fx, "idle");
    let report = fx.scan();
    let h = Harness::new(&fx);
    let proposal = BatchProposal::from_report(&report, &[id_of(&report, &node)], fx.quarantine_target()).unwrap();
    let id = proposal.id().to_string();
    let batch = proposal.confirm(&id, now_ms()).unwrap();
    let mut journal = Journal::start(&h.data_dir, &batch, None).unwrap();
    journal.step(0, ItemStep::Revalidating, now_ms()).unwrap();
    drop(journal);

    let view = executor::recover(journal::read(&h.data_dir).unwrap(), &h.env(), &mut SilentBatchObserver).unwrap();
    assert_eq!(view.items[0].status, ItemStatus::NotProcessed);
    assert!(node.join(r"a\index.js").exists());
}

/// AC-27 (RULE-10)
#[test]
fn ac27_pnpm_store_prune_runs_with_the_official_command_after_the_node_modules() {
    let fx = Fixture::new("batch-pnpm");
    let node = idle_project(&fx, "idle");
    let store = fx.path(r"Users\dev\AppData\Local\pnpm\store");
    fx.file(r"Users\dev\AppData\Local\pnpm\store\v10\files\00\orphan", 4000);
    let report = fx.scan();
    let mut h = Harness::new(&fx);
    h.tools.watched = Some(node.clone());

    let ids = [id_of(&report, &store), id_of(&report, &node)];
    let proposal = BatchProposal::from_report(&report, &ids, fx.quarantine_target()).unwrap();
    let shown = proposal.view();
    assert_eq!(shown.items.last().map(|i| i.action), Some(ItemAction::Command), "pnpm store prune is ordered last");
    let line = shown.items.last().unwrap().command_line.clone().unwrap();
    assert_eq!(line, format!("pnpm store prune --store-dir {}", store.display()));
    let view = executor::run(proposal.confirm(&shown.id, now_ms()).unwrap(), &h.env(), &mut SilentBatchObserver);

    let calls = h.tools.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].program, "pnpm");
    assert_eq!(calls[0].args, vec!["store".to_string(), "prune".into(), "--store-dir".into(), store.display().to_string()]);
    assert_eq!(*h.tools.watched_existed.borrow(), vec![false], "node_modules were already gone when the prune ran");
    assert_eq!(item(&view, &store).status, ItemStatus::Done);
    assert!(store.join(r"v10\files\00\orphan").exists(), "the store folder itself is never deleted");
}

fn windows_temp_fixture(fx: &Fixture) -> (PathBuf, PathBuf) {
    fx.file(r"Windows\Temp\a.tmp", 100);
    fx.file(r"Windows\Temp\sub\b.tmp", 100);
    fx.file(r"Windows\SoftwareDistribution\Download\pkg\c.cab", 300);
    (fx.path(r"Windows\Temp"), fx.path(r"Windows\SoftwareDistribution\Download"))
}

/// AC-55 (RULE-09)
#[test]
fn ac55_uac_refused_fails_the_windows_temp_items_with_the_reason_and_the_batch_goes_on() {
    let fx = Fixture::new("batch-uac-no");
    let node = idle_project(&fx, "idle");
    let (temp, download) = windows_temp_fixture(&fx);
    let report = fx.scan();
    let mut h = Harness::new(&fx);
    h.elevation.refuse = true;

    let view = h.run(&report, &[id_of(&report, &temp), id_of(&report, &node), id_of(&report, &download)]);
    assert_eq!(h.elevation.requests.borrow().len(), 1, "elevation is requested once for the batch");
    assert_eq!(h.elevation.requests.borrow()[0].entries.len(), 3);
    for path in [&temp, &download] {
        assert_eq!(item(&view, path).status, ItemStatus::Failed);
        assert_eq!(item(&view, path).reason.as_deref(), Some("permissão recusada"));
    }
    assert!(temp.join("a.tmp").exists() && download.join(r"pkg\c.cab").exists());
    assert_eq!(item(&view, &node).status, ItemStatus::Done);
}

/// AC-55: aceito o UAC, o processo elevado esvazia só as entradas da varredura.
#[test]
fn ac55_uac_accepted_cleans_the_windows_temp_entries() {
    let fx = Fixture::new("batch-uac-yes");
    let (temp, download) = windows_temp_fixture(&fx);
    let report = fx.scan();
    let h = Harness::new(&fx);

    let view = h.run(&report, &[id_of(&report, &temp), id_of(&report, &download)]);
    assert!(view.items.iter().all(|i| i.status == ItemStatus::Done), "{:?}", view.items);
    assert!(temp.is_dir() && fs::read_dir(&temp).unwrap().next().is_none(), "the folder stays, empty");
    assert!(!download.join("pkg").exists());
}

/// RULE-09: o processo elevado recusa operação desconhecida e caminho fora das pastas fixas.
#[test]
fn rule09_elevated_process_refuses_unknown_operations_and_paths_outside_the_fixed_folders() {
    let fx = Fixture::new("batch-elevated-refuse");
    let windows = fx.path("Windows");
    assert!(elevated::parse_request(r#"{"operation":"format-disk","entries":[]}"#).is_err());
    assert!(elevated::parse_request(r#"{"operation":"clean-windows-temp","entries":[],"extra":1}"#).is_err());
    let ok = elevated::parse_request(&format!(
        r#"{{"operation":"clean-windows-temp","entries":[{}]}}"#,
        serde_json::to_string(&windows.join(r"Temp\a.tmp")).unwrap()
    ))
    .unwrap();
    assert!(elevated::validate_entries(&ok, &windows).is_ok());

    let victim = fx.file(r"dev\keep\important.txt", 10);
    for path in [victim.clone(), windows.join(r"Temp\..\System32"), windows.join("Temp"), windows.join(r"Temp\sub\deep.tmp")] {
        let request = ElevatedRequest::clean_windows_temp(vec![path.clone()]);
        assert!(elevated::validate_entries(&request, &windows).is_err(), "{} must be refused", path.display());
        let result = elevated::execute(&request, &windows);
        assert!(result.error.is_some() && result.entries.is_empty());
    }
    assert!(victim.exists());
}

/// AC-app-i18n-06: o processo elevado recebe o idioma do app por argumento e devolve as recusas
/// nele; um caminho na recusa aparece igual (AC-app-i18n-15).
#[test]
fn ac_app_i18n_06_the_elevated_process_refuses_in_the_language_it_receives() {
    let fx = Fixture::new("batch-elevated-language");
    let victim = fx.file(r"dev\keep\important.txt", 10);
    let request = serde_json::to_string(&ElevatedRequest::clean_windows_temp(vec![victim.clone()])).unwrap();
    let refusal = |name: &str, language: Option<&str>| {
        let path = fx.text(&format!(r"elevated\{name}.json"), &request);
        let mut args = vec!["aioson-os-monitor.exe".into(), elevated::ELEVATED_FLAG.into(), path.clone().into_os_string()];
        if let Some(tag) = language {
            args.extend([elevated::LANGUAGE_FLAG.into(), tag.into()]);
        }
        assert_eq!(elevated::run_if_requested(args), Some(2), "a refused request exits with 2");
        let result: serde_json::Value = serde_json::from_str(&fs::read_to_string(path.with_extension("result.json")).unwrap()).unwrap();
        result["error"].as_str().unwrap().to_string()
    };

    let english = refusal("en", Some("en"));
    assert_eq!(english, format!("request refused: {} is outside the allowed folders", victim.display()));
    let portuguese = refusal("pt", Some("pt-BR"));
    assert_eq!(portuguese, format!("pedido recusado: {} está fora das pastas permitidas", victim.display()));
    assert!(victim.exists());
}

/// RULE-06: sem quarentena, um item incerto do lote é pulado e nunca apagado de vez.
/// AC-33
#[test]
fn ac33_each_batch_is_recorded_in_the_history_and_the_audit_log() {
    let fx = Fixture::new("batch-history");
    let node = idle_project(&fx, "idle");
    let target = rust_project(&fx, "rusty");
    let report = fx.scan();
    fx.file(r"dev\rusty\target\debug\new.o", 10);
    let h = Harness::new(&fx);
    assert!(history::read_batches(&h.data_dir).is_empty());

    let view = h.run(&report, &[id_of(&report, &node), id_of(&report, &target)]);
    let batches = history::read_batches(&h.data_dir);
    assert_eq!(batches.len(), 1);
    let recorded = &batches[0];
    assert_eq!(recorded.id, view.id);
    assert_eq!(recorded.trigger, aioson_os_monitor_lib::scan::ScanTrigger::Manual);
    assert!(recorded.finished_at_ms.is_some());
    assert_eq!(recorded.items.len(), 2);
    assert_eq!(item(recorded, &node).status, ItemStatus::Done);
    assert_eq!(item(recorded, &node).rule, catalog::NODE_MODULES);
    assert_eq!(item(recorded, &target).reason.as_deref(), Some("mudou desde a varredura"));

    let audit = fs::read_to_string(h.data_dir.join(history::AUDIT_FILE)).unwrap();
    let kinds: Vec<String> = audit
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["kind"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(kinds, vec!["batch-confirmed", "item", "item", "batch-finished"]);
    assert!(audit.contains(&serde_json::to_string(&node.display().to_string()).unwrap()));
}

/// AC-app-i18n-14: um lote gravado em pt-BR continua abrindo depois da troca com o motivo como foi
/// escrito; o lote feito depois da troca grava o motivo em inglês (RULE-app-i18n-05).
#[test]
fn ac_app_i18n_14_stored_batch_reasons_keep_their_language_and_new_ones_follow_the_switch() {
    let fx = Fixture::new("batch-history-language");
    let target = rust_project(&fx, "rusty");
    let report = fx.scan();
    fx.file(r"dev\rusty\target\debug\new.o", 10);
    let h = Harness::new(&fx);
    h.run(&report, &[id_of(&report, &target)]);

    let english = Fixture::new("batch-history-language-en");
    let target_en = rust_project(&english, "rusty");
    let report_en = english.scan();
    english.file(r"dev\rusty\target\debug\new.o", 10);
    let h_en = Harness::new(&english);
    i18n::with_language("en", || h_en.run(&report_en, &[id_of(&report_en, &target_en)]));

    let before = i18n::with_language("en", || history::read_batches(&h.data_dir));
    assert_eq!(item(&before[0], &target).reason.as_deref(), Some("mudou desde a varredura"));
    let after = history::read_batches(&h_en.data_dir);
    assert_eq!(item(&after[0], &target_en).reason.as_deref(), Some("changed since the scan"));
}

/// AC-33: as leituras de espaço entram no log sem uma linha a cada leitura.
#[test]
fn ac33_space_readings_are_logged_on_state_change_and_not_on_every_read() {
    use aioson_os_monitor_lib::monitor::crossing::DiskState;
    use aioson_os_monitor_lib::monitor::DiskStatus;
    let fx = Fixture::new("batch-readings");
    let data = fx.path("appdata");
    let state = AppState::new(data.clone(), LoadedSettings { settings: Settings::default(), warning: None });
    let reading = |free_gb: u64, state: DiskState, at: u64| DiskStatus {
        drive: "C:".into(),
        free_bytes: free_gb * 1024 * 1024 * 1024,
        total_bytes: 500 * 1024 * 1024 * 1024,
        state,
        read_at_ms: at,
        warning_gb: 15.0,
        critical_gb: 5.0,
        interval_secs: 60,
    };
    let t = now_ms() as u64;
    state.readings().record(&data, &reading(20, DiskState::Healthy, t));
    state.readings().record(&data, &reading(20, DiskState::Healthy, t + 60_000));
    state.readings().record(&data, &reading(14, DiskState::Warning, t + 120_000));
    let lines = fs::read_to_string(data.join(history::AUDIT_FILE)).unwrap();
    assert_eq!(lines.lines().count(), 2);
    assert!(lines.contains("\"state\":\"warning\""));
}
