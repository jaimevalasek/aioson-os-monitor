//! "Analisar agora" no app: varredura em thread própria, com IO em prioridade baixa e progresso
//! por evento, seguida da revisão por IA, e "Ignorar sempre" (vira caminho protegido nas configurações).
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::{ScanContext, ScanObserver, ScanReport, ScanTrigger, protect, run_scan};
use crate::ai::service as ai_service;
use crate::app_state::AppState;
use crate::settings::service as settings_service;

pub const PROGRESS_EVENT: &str = "scan-progress";
pub const FINISHED_EVENT: &str = "scan-finished";
/// O mesmo relatório com itens a menos (depois de um lote) ou proteção recalculada.
pub const UPDATED_EVENT: &str = "scan-updated";
const LOG_LINES: usize = 4;
const EMIT_EVERY: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanStatus {
    #[default]
    Idle,
    Scanning,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub percent: u8,
    pub current: String,
    /// Últimos locais terminados, do mais antigo ao atual.
    pub log: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSnapshot {
    pub status: ScanStatus,
    pub progress: Option<ScanProgress>,
    pub report: Option<ScanReport>,
    pub error: Option<String>,
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A varredura roda em segundo plano: o Windows dá prioridade de IO e de CPU ao resto da máquina.
#[cfg(windows)]
pub(crate) fn enter_background_mode() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }
    const THREAD_MODE_BACKGROUND_BEGIN: i32 = 0x0001_0000;
    // SAFETY: pseudo-handle da própria thread e constante documentada do Windows.
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

#[cfg(not(windows))]
pub(crate) fn enter_background_mode() {}

struct ProgressEmitter {
    app: AppHandle,
    progress: ScanProgress,
    last_emit: Instant,
}

impl ProgressEmitter {
    fn emit(&mut self) {
        self.last_emit = Instant::now();
        self.app.state::<AppState>().set_scan_progress(self.progress.clone());
        let _ = self.app.emit(PROGRESS_EVENT, &self.progress);
    }
}

impl ScanObserver for ProgressEmitter {
    fn unit(&mut self, done: usize, total: usize, label: &str) {
        self.progress.percent = ((done * 100) / total.max(1)).min(100) as u8;
        if !label.is_empty() {
            self.progress.current = label.to_string();
            self.progress.log.push(label.to_string());
            let excess = self.progress.log.len().saturating_sub(LOG_LINES);
            self.progress.log.drain(..excess);
        }
        self.emit();
    }

    fn dir(&mut self, path: &Path) {
        if self.last_emit.elapsed() >= EMIT_EVERY {
            self.progress.current = path.display().to_string();
            self.emit();
        }
    }
}

/// "Analisar agora": começa uma varredura e devolve o estado "varrendo"; o fim chega pelo evento
/// `scan-finished`.
pub fn start(app: &AppHandle) -> Result<ScanSnapshot, String> {
    start_with_trigger(app, ScanTrigger::Manual)
}

/// Varredura pedida por `trigger` (o monitor pede `Warning` ou `Critical` ao cruzar os limites).
/// A lista por regras sai assim que a varredura termina; a revisão por IA vem depois (AC-17).
pub fn start_with_trigger(app: &AppHandle, trigger: ScanTrigger) -> Result<ScanSnapshot, String> {
    let state = app.state::<AppState>();
    let context = ScanContext::from_settings(&state.settings(), now_ms())
        .map_err(|err| format!("Não foi possível localizar as pastas do usuário ({err})."))?;
    state.begin_scan()?;
    let snapshot = state.scan_snapshot();
    let handle = app.clone();
    let spawned = thread::Builder::new().name("scan".into()).spawn(move || {
        enter_background_mode();
        let mut observer = ProgressEmitter { app: handle.clone(), progress: ScanProgress::default(), last_emit: Instant::now() };
        let mut report = run_scan(&context, &mut observer);
        report.trigger = trigger;
        let state = handle.state::<AppState>();
        report.ai = ai_service::initial_state(&state.settings());
        let started_at_ms = report.started_at_ms;
        state.finish_scan(report);
        let _ = handle.emit(FINISHED_EVENT, state.scan_snapshot());
        ai_service::start(&handle, started_at_ms);
    });
    if let Err(err) = spawned {
        let message = format!("Não foi possível iniciar a análise ({err}).");
        state.fail_scan(message.clone());
        return Err(message);
    }
    Ok(snapshot)
}

fn candidate_path(state: &AppState, id: &str) -> Result<(String, bool), String> {
    let snapshot = state.scan_snapshot();
    let candidate = snapshot
        .report
        .as_ref()
        .and_then(|report| report.candidates.iter().find(|c| c.id == id))
        .ok_or_else(|| "Este item não está mais na análise.".to_string())?;
    Ok((candidate.path.clone(), candidate.scan_protection.is_some()))
}

/// "Ignorar sempre" (AC-22): o caminho do item vira caminho protegido do usuário.
pub fn protect_candidate(app: &AppHandle, id: &str) -> Result<ScanSnapshot, String> {
    let state = app.state::<AppState>();
    let (path, is_builtin_protected) = candidate_path(&state, id)?;
    if is_builtin_protected {
        return Err("Este item já está protegido.".to_string());
    }
    let normalized = protect::normalize(&path);
    let settings = state.update_settings(|settings| {
        if !settings.protected_paths.iter().any(|p| protect::normalize(p) == normalized) {
            settings.protected_paths.push(path.clone());
        }
    })?;
    state.reapply_protection(&settings.protected_paths);
    settings_service::emit_updated(app);
    Ok(state.scan_snapshot())
}

/// "Desfazer" do "Ignorar sempre": tira o caminho do item dos protegidos do usuário.
pub fn unprotect_candidate(app: &AppHandle, id: &str) -> Result<ScanSnapshot, String> {
    let state = app.state::<AppState>();
    let (path, _) = candidate_path(&state, id)?;
    let normalized = protect::normalize(&path);
    let settings = state.update_settings(|settings| {
        settings.protected_paths.retain(|p| protect::normalize(p) != normalized);
    })?;
    state.reapply_protection(&settings.protected_paths);
    settings_service::emit_updated(app);
    Ok(state.scan_snapshot())
}
