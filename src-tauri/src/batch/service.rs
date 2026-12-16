//! Lote no app: monta a proposta do modal a partir do relatório guardado, executa o lote
//! confirmado em thread própria com progresso por evento, cancela e, ao abrir, retoma um lote
//! que o app deixou pela metade. O lote da limpeza automática roda pelo mesmo caminho, com I/O em
//! baixa prioridade e as exclusões conferidas em cada item (`run_automatic`).
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::thread;

use tauri::{AppHandle, Emitter, Manager};

use super::actions::SystemTools;
use super::executor::{self, BatchObserver, ExecEnv};
use super::journal::{self, JournalState};
use super::{BatchItem, BatchProposal, BatchStatus, BatchView, ConfirmedBatch, ItemOutcome, ItemStatus, ProposalView};
use crate::app_state::AppState;
use crate::i18n;
use crate::elevated::SystemElevation;
use crate::monitor::{self, disk};
use crate::quarantine::transfer::SystemCopier;
use crate::quarantine::{self, QuarantineTarget, service as quarantine_service};
use crate::pressure::processes::ProcessReader;
use crate::scan::{Locations, evidence};
use crate::scan::protect::Protector;
use crate::scan::service::{self as scan_service, now_ms};

pub const PROGRESS_EVENT: &str = "batch-progress";
pub const FINISHED_EVENT: &str = "batch-finished";

fn free_space() -> Option<u64> {
    disk::read_space(monitor::MONITORED_DRIVE).ok().map(|space| space.free_bytes)
}

fn locations() -> Result<Locations, String> {
    Locations::from_env().map_err(|err| i18n::t_with("settings.error.user_folders", &[("error", &err)]))
}

struct EmitObserver {
    app: AppHandle,
}

impl BatchObserver for EmitObserver {
    fn changed(&mut self, view: &BatchView) {
        let state = self.app.state::<AppState>();
        let mut view = view.clone();
        // O pedido de cancelar vale desde o clique, antes de o executor chegar ao próximo item.
        view.cancel_requested |= view.status == BatchStatus::Running && state.cancel_flag().load(Ordering::SeqCst);
        state.set_batch_view(Some(view.clone()));
        let _ = self.app.emit(PROGRESS_EVENT, &view);
    }
}

/// Roda `work` com o ambiente real: locais do usuário, caminhos protegidos de agora, UAC e comandos.
fn with_env<R>(app: &AppHandle, work: impl FnOnce(&ExecEnv<'_>) -> R) -> Result<R, String> {
    let state = app.state::<AppState>();
    let locations = locations()?;
    let user_paths = state.settings().protected_paths;
    let protector = Protector::new(&locations.claude_home, &locations.codex_home, &user_paths);
    let elevation = SystemElevation { data_dir: state.data_dir().to_path_buf() };
    let env = ExecEnv {
        data_dir: state.data_dir(),
        protector: &protector,
        user_paths: &user_paths,
        clock: &now_ms,
        free_space: &free_space,
        cancel: state.cancel_flag(),
        tools: &SystemTools,
        elevation: &elevation,
        copier: &SystemCopier,
        dest_free_space: &quarantine::system_free_space,
    };
    Ok(work(&env))
}

/// "Revisar e confirmar" (AC-23): o lote dos itens marcados, montado do relatório que a tela mostra.
pub fn prepare(app: &AppHandle, report_started_at_ms: i64, ids: &[String]) -> Result<ProposalView, String> {
    let state = app.state::<AppState>();
    state.check_can_start_batch()?;
    let report = state
        .report_by_started_at(report_started_at_ms)
        .ok_or_else(|| i18n::t("batch_exec.error.list_gone"))?;
    let settings = state.settings();
    let target = QuarantineTarget {
        dir: PathBuf::from(&settings.quarantine_dir),
        retention_days: settings.quarantine_retention_days,
    };
    let proposal = BatchProposal::from_report(&report, ids, target)?;
    let view = proposal.view();
    state.set_proposal(proposal);
    Ok(view)
}

/// "Cancelar" ou Esc no modal: nada é executado e a proposta deixa de valer.
pub fn discard(app: &AppHandle, proposal_id: &str) {
    app.state::<AppState>().discard_proposal(proposal_id);
}

/// "Limpar X GB" no modal: só a proposta mostrada, com o mesmo id, vira lote (AC-24).
pub fn confirm(app: &AppHandle, proposal_id: &str) -> Result<BatchView, String> {
    let state = app.state::<AppState>();
    let proposal = state
        .take_shown_proposal(proposal_id)
        .ok_or_else(|| i18n::t("batch_exec.error.no_proposal"))?;
    let batch = proposal.confirm(proposal_id, now_ms())?;
    let current = state.report_by_started_at(batch.scan_started_at_ms())
        .ok_or_else(|| i18n::t("batch_exec.error.list_gone"))?;
    let invalid: Vec<String> = batch.items().iter().filter(|item| {
        !current.candidates.iter().any(|c| {
            c.id == item.candidate_id && c.entries == item.entries
                && c.entry_stamps == item.entry_stamps && c.scan_protection.is_none()
                && (c.is_user_protected || super::ItemAction::for_candidate(c) == item.action)
        })
    }).map(|item| item.candidate_id.clone()).collect();
    locations()?;
    state.begin_batch()?;
    let view = BatchView::for_batch(&batch);
    state.set_batch_view(Some(view.clone()));
    let handle = app.clone();
    let spawned = thread::Builder::new()
        .name("batch".into())
        .spawn(move || run_in_background(handle, batch, invalid));
    if let Err(err) = spawned {
        state.set_batch_view(None);
        state.end_batch();
        return Err(i18n::t_with("batch_exec.error.start", &[("err", &err)]));
    }
    Ok(view)
}

/// Exclusões conferidas em cada item do lote automático, já na thread do lote.
pub type AutoGuard = Box<dyn Fn(&BatchItem) -> Option<String> + Send>;
/// O que roda quando o lote automático termina (a notificação).
pub type AutoDone = Box<dyn FnOnce(&AppHandle, &BatchView) + Send>;

/// Limpeza automática (RULE-06): o lote vem de `ConfirmedBatch::automatic`, roda em thread própria
/// com I/O e CPU em segundo plano, confere `guard` em cada item e chama `done` ao terminar. Recusa,
/// como o lote confirmado, durante uma varredura, outro lote ou uma ação da quarentena (RULE-15).
pub fn run_automatic(app: &AppHandle, batch: ConfirmedBatch, guard: AutoGuard, done: AutoDone) -> Result<(), String> {
    let state = app.state::<AppState>();
    locations()?;
    state.begin_batch()?;
    state.set_batch_view(Some(BatchView::for_batch(&batch)));
    let handle = app.clone();
    let spawned = thread::Builder::new().name("auto-clean".into()).spawn(move || {
        scan_service::enter_background_mode();
        let view = execute(&handle, batch, &*guard);
        if let Some(view) = &view {
            done(&handle, view);
        }
        finish(&handle, view);
    });
    if let Err(err) = spawned {
        state.set_batch_view(None);
        state.end_batch();
        return Err(i18n::t_with("batch_exec.error.auto_start", &[("err", &err)]));
    }
    Ok(())
}

/// Executa o lote com o ambiente real; sem ele, o lote fecha interrompido e nada é tocado.
fn execute(app: &AppHandle, batch: ConfirmedBatch, guard: executor::ItemGuard<'_>) -> Option<BatchView> {
    let mut observer = EmitObserver { app: app.clone() };
    match with_env(app, |env| executor::run_guarded(batch, env, guard, &mut observer)) {
        Ok(view) => Some(view),
        Err(reason) => app.state::<AppState>().batch_view().map(|mut view| {
            for item in &mut view.items {
                item.apply(&ItemOutcome::not_processed(reason.clone()));
            }
            view.finish(BatchStatus::Interrupted, None, now_ms());
            view
        }),
    }
}

fn run_in_background(app: AppHandle, batch: ConfirmedBatch, invalid: Vec<String>) {
    let view = execute(&app, batch, &|item| {
        if invalid.contains(&item.candidate_id) {
            return Some(i18n::t("batch_exec.error.proposal_mismatch"));
        }
        current_use(item)
    });
    finish(&app, view);
}

fn current_use(item: &BatchItem) -> Option<String> {
    let path = match item.project_root.as_deref() {
        Some(root) => root,
        None if item.entries.len() == 1 || item.action == super::ItemAction::Command => &item.path,
        None => return None, // Aggregates check individual entry handles, never the entire Temp tree.
    };
    match ProcessReader::new().and_then(|mut reader| reader.read()) {
        Err(reason) => Some(reason),
        Ok(table) => evidence::in_use_now(&item.rule, path, &table).then(|| i18n::t("batch_exec.skip.in_use")),
    }
}

/// Fim do lote: tira da lista o que saiu, solta a trava, lê o C: de novo e avisa as janelas.
fn finish(app: &AppHandle, view: Option<BatchView>) {
    let state = app.state::<AppState>();
    if let Some(view) = &view {
        state.remove_candidates(&view.done_candidate_ids());
    }
    state.set_batch_view(view.clone());
    state.end_batch();
    let _ = monitor::read_now(app);
    let _ = app.emit(scan_service::UPDATED_EVENT, state.scan_snapshot());
    quarantine_service::emit_updated(app);
    if let Some(view) = view {
        let _ = app.emit(FINISHED_EVENT, view);
    }
}

/// "Cancelar" na execução (AC-31).
pub fn cancel(app: &AppHandle) -> Result<BatchView, String> {
    let view = app.state::<AppState>().request_cancel()?;
    let _ = app.emit(PROGRESS_EVENT, &view);
    Ok(view)
}

/// Ao abrir: um diário deixado por um lote interrompido é retomado em segundo plano (AC-32); a
/// tela já encontra o lote como interrompido.
pub fn recover_on_start(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(journal_state) = journal::read(state.data_dir()) else {
        // Sem diário, ou ilegível desde a primeira linha: nada a retomar.
        journal::discard(state.data_dir());
        return;
    };
    if journal_state.end.is_some() {
        let _ = with_env(app, |env| executor::recover(journal_state, env, &mut executor::SilentBatchObserver));
        return;
    }
    if state.begin_batch().is_err() {
        return;
    }
    state.set_batch_view(Some(interrupted_view(&journal_state)));
    let handle = app.clone();
    let spawned = thread::Builder::new().name("batch-recovery".into()).spawn(move || {
        let mut observer = EmitObserver { app: handle.clone() };
        let view = with_env(&handle, |env| executor::recover_guarded(journal_state, env, &current_use, &mut observer)).ok().flatten();
        finish(&handle, view);
    });
    if spawned.is_err() {
        state.end_batch();
    }
}

fn interrupted_view(journal_state: &JournalState) -> BatchView {
    let mut view = BatchView::new(&journal_state.id, journal_state.trigger, journal_state.confirmed_at_ms, &journal_state.items);
    view.origin = journal_state.origin;
    view.interrupted_at_ms = Some(journal_state.last_at_ms.unwrap_or(journal_state.confirmed_at_ms));
    for (item, outcome) in view.items.iter_mut().zip(&journal_state.outcomes) {
        match outcome {
            Some(outcome) => item.apply(outcome),
            None => item.status = ItemStatus::Waiting,
        }
    }
    view
}
