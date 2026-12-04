//! Quarentena no app: a tela e o widget, "Restaurar" e "Apagar agora" confirmados no modal, a
//! expiração ao abrir e a cada leitura do monitor e a retomada dos manifestos após reinstalar.
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::restore::{self, RestoreReport};
use super::transfer::SystemCopier;
use super::{QuarantineView, build_view, expiry, index};
use crate::app_state::AppState;
use crate::monitor;
use crate::scan::service::now_ms;

pub const UPDATED_EVENT: &str = "quarantine-updated";

pub fn view(app: &AppHandle) -> QuarantineView {
    let state = app.state::<AppState>();
    let settings = state.settings();
    build_view(
        state.data_dir(),
        Path::new(&settings.quarantine_dir),
        settings.quarantine_retention_days,
        state.quarantine_blocked_reason(),
    )
}

/// Avisa as janelas (tela Quarentena e widget do Painel).
pub fn emit_updated(app: &AppHandle) {
    let _ = app.emit(UPDATED_EVENT, view(app));
}

/// Roda `work` com a marca de ação da quarentena (RULE-15) e avisa as janelas depois.
fn exclusive<R>(app: &AppHandle, work: impl FnOnce(&Path) -> Result<R, String>) -> Result<R, String> {
    let state = app.state::<AppState>();
    state.begin_quarantine()?;
    let result = work(state.data_dir());
    state.end_quarantine();
    emit_updated(app);
    result
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResultView {
    pub report: RestoreReport,
    pub quarantine: QuarantineView,
}

/// "Restaurar" confirmado no modal (AC-35).
pub fn restore(app: &AppHandle, id: &str) -> Result<RestoreResultView, String> {
    let report = exclusive(app, |data_dir| restore::restore_record(data_dir, id, &SystemCopier, now_ms()))?;
    let _ = monitor::read_now(app);
    Ok(RestoreResultView { report, quarantine: view(app) })
}

/// "Apagar agora" confirmado no modal (AC-36).
pub fn purge(app: &AppHandle, id: &str) -> Result<QuarantineView, String> {
    exclusive(app, |data_dir| expiry::purge_now(data_dir, id, now_ms()))?;
    Ok(view(app))
}

/// Expiração das datas fixadas (AC-36): ao abrir e a cada leitura; espera um lote ou outra ação.
pub fn expire_due(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.begin_quarantine().is_err() {
        return;
    }
    let report = expiry::run(state.data_dir(), now_ms());
    state.end_quarantine();
    if report.changed() {
        emit_updated(app);
    }
}

/// Ao abrir: os manifestos da pasta atual voltam ao índice (reinstalação) e os vencidos saem.
pub fn start(app: &AppHandle) {
    let state = app.state::<AppState>();
    let dir = PathBuf::from(state.settings().quarantine_dir);
    let _ = index::import_manifests(state.data_dir(), &dir);
    expire_due(app);
}
