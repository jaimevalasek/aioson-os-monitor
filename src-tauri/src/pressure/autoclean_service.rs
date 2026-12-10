//! Limpeza automática do regenerável no app (CAP-auto-clean): o cruzamento do aviso de disco marca
//! a limpeza pendente (`mark_pending`, chamado pelo monitor do C:); a cada leitura do laço de
//! pressão, `follow` guarda a leitura de processos e passa pelo portão de `autoclean::gate`. Quando
//! ele abre, monta o lote automático com a seleção da RULE-06, roda com I/O em baixa prioridade,
//! confere as exclusões de novo em cada item e, no fim, avisa o espaço liberado com "Ver no
//! Histórico" (AC-PG-44 a AC-PG-47).
use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{AppHandle, Manager};

use super::autoclean::{self, AutoCleanView, Gate, GateInput, ProcessUsage, ReportFacts};
use super::reading::PressureView;
use super::service::PressureState;
use crate::app_state::{AppState, Operation, lock};
use crate::batch::service as batch_service;
use crate::batch::{BatchView, ConfirmedBatch, ItemStatus};
use crate::monitor::crossing::DiskState;
use crate::monitor::{notify, now_ms};
use crate::quarantine::QuarantineTarget;

/// O que a limpeza automática guarda entre leituras.
#[derive(Default)]
pub struct AutoCleanState {
    /// Quando o cruzamento do aviso pediu a análise (ms).
    pending_since_ms: Mutex<Option<i64>>,
    /// A última leitura de processos que deu certo: a conferência de cada item usa esta.
    usage: Mutex<Option<ProcessUsage>>,
}

impl AutoCleanState {
    fn usage(&self) -> Option<ProcessUsage> {
        lock(&self.usage).clone()
    }
}

/// O cruzamento do aviso (ou o app aberto já abaixo dele) pediu a análise: a limpeza roda depois
/// dela e da revisão da IA (AC-PG-44).
pub fn mark_pending(app: &AppHandle, at_ms: i64) {
    if let Some(state) = app.try_state::<AutoCleanState>() {
        *lock(&state.pending_since_ms) = Some(at_ms);
    }
}

fn is_enabled(app: &AppHandle) -> bool {
    app.state::<PressureState>().config().auto_clean
}

/// Uma leitura do laço de pressão: guarda os processos e, com o portão aberto, começa o lote.
pub fn follow(app: &AppHandle, view: &PressureView, tools: Option<Vec<autoclean::SharedTool>>) -> AutoCleanView {
    let state = app.state::<AutoCleanState>();
    let enabled = is_enabled(app);
    if let Some(tools) = tools.filter(|_| view.processes_error.is_none()) {
        *lock(&state.usage) = Some(ProcessUsage::new(view.read_at_ms, &view.trees, tools));
    }
    let pending = *lock(&state.pending_since_ms);
    if pending.is_none() {
        return AutoCleanView { enabled, waiting: None };
    }
    let app_state = app.state::<AppState>();
    let (disk_below_warning, disk_critical) = match app_state.reading() {
        Ok(status) => (status.state != DiskState::Healthy, status.state == DiskState::Critical),
        Err(_) => (true, false),
    };
    let snapshot = app_state.scan_snapshot();
    let operation = app_state.operation();
    let input = GateInput {
        enabled,
        pending_since_ms: pending,
        report: snapshot.report.as_ref().map(|report| ReportFacts { started_at_ms: report.started_at_ms, ai: report.ai.status }),
        is_scanning: operation == Operation::Scanning,
        is_batch_running: operation == Operation::RunningBatch,
        memory: view.memory_state,
        cpu: view.cpu_state,
        processes_ok: view.processes_error.is_none(),
        disk_below_warning,
        disk_critical,
    };
    match autoclean::gate(&input) {
        Gate::Idle => AutoCleanView { enabled, waiting: None },
        Gate::Off | Gate::Dropped => {
            *lock(&state.pending_since_ms) = None;
            AutoCleanView { enabled, waiting: None }
        }
        Gate::Wait(reason) => AutoCleanView { enabled, waiting: Some(crate::i18n::t(reason)) },
        Gate::Run => {
            *lock(&state.pending_since_ms) = None;
            if let Some(report) = snapshot.report.as_ref() {
                start(app, report);
            }
            AutoCleanView { enabled, waiting: None }
        }
    }
}

/// Monta o lote com a seleção da RULE-06 e roda. Sem item elegível, nada acontece: os incertos,
/// os protegidos e os itens em uso continuam na Revisão.
fn start(app: &AppHandle, report: &crate::scan::ScanReport) {
    let Some(usage) = app.state::<AutoCleanState>().usage() else { return };
    let selection = autoclean::select(report, &usage);
    if selection.ids.is_empty() {
        return;
    }
    let settings = app.state::<AppState>().settings();
    let target = QuarantineTarget { dir: PathBuf::from(&settings.quarantine_dir), retention_days: settings.quarantine_retention_days };
    let Ok(batch) = ConfirmedBatch::automatic(report, &selection.ids, target, now_ms() as i64) else { return };
    let handle = app.clone();
    let guard: batch_service::AutoGuard = Box::new(move |item| {
        let usage = handle.state::<AutoCleanState>().usage();
        autoclean::guard(&item.rule, item.project_root.as_deref(), is_enabled(&handle), usage.as_ref(), now_ms())
    });
    let done: batch_service::AutoDone = Box::new(notify_done);
    let _ = batch_service::run_automatic(app, batch, guard, done);
}

/// "Limpeza automática: 3,2 GB liberados", com "Ver no Histórico" (AC-PG-45). Sem item que saiu,
/// não há o que avisar.
fn notify_done(app: &AppHandle, view: &BatchView) {
    let done = view.items.iter().filter(|item| item.status == ItemStatus::Done).count();
    if done > 0 {
        notify::show_auto_clean(app, view.freed_bytes, done);
    }
}
