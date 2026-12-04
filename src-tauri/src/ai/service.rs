//! Revisão por IA no app: começa quando a varredura termina (manual ou automática, AC-03, AC-17),
//! roda em thread própria enquanto a lista por regras já está na tela, registra os tokens no log e
//! atualiza só a lista (AC-53). "Tentar de novo" roda outra vez para a mesma lista.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::provider::{self, CliRunner};
use super::{AiReviewState, AiStatus, ReviewRequest, run_review};
use crate::app_state::{AppState, lock};
use crate::history::{self, AuditEvent};
use crate::scan::ScanReport;
use crate::scan::service::now_ms;
use crate::settings::{AiProvider, Settings};

pub const UPDATED_EVENT: &str = "ai-review-updated";
pub const RETRY_BUSY: &str = "A revisão por IA desta lista já está em andamento.";

/// A revisão em andamento: o relatório e o sinal que a interrompe quando outra começa.
#[derive(Default)]
pub struct AiState {
    running: Mutex<Option<(i64, Arc<AtomicBool>)>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiReviewUpdate {
    pub report: ScanReport,
}

/// Estado com que a lista nasce: "IA analisando" ou, com "Sem IA", só as regras.
pub fn initial_state(settings: &Settings) -> AiReviewState {
    match settings.ai_provider {
        AiProvider::None => AiReviewState::default(),
        provider => AiReviewState::pending(provider),
    }
}

/// As chamadas como a tela de Configurações mostra.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiCalls {
    pub claude: String,
    pub codex: String,
    pub none: String,
}

pub fn calls() -> AiCalls {
    AiCalls {
        claude: provider::display_call(AiProvider::Claude),
        codex: provider::display_call(AiProvider::Codex),
        none: provider::display_call(AiProvider::None),
    }
}

fn emit(app: &AppHandle, report: Option<ScanReport>) {
    if let Some(report) = report {
        let _ = app.emit(UPDATED_EVENT, AiReviewUpdate { report });
    }
}

/// Começa a revisão da lista `started_at_ms`, interrompendo a de outra lista (só a mais nova vale).
pub fn start(app: &AppHandle, started_at_ms: i64) {
    let state = app.state::<AppState>();
    let settings = state.settings();
    let Some(report) = state.report_by_started_at(started_at_ms) else { return };
    if report.ai.status != AiStatus::Pending {
        return;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let ai = app.state::<AiState>();
        let mut running = lock(&ai.running);
        if let Some((_, previous)) = running.as_ref() {
            previous.store(true, Ordering::SeqCst);
        }
        *running = Some((started_at_ms, cancel.clone()));
    }
    let handle = app.clone();
    let spawned = thread::Builder::new().name("ai-review".into()).spawn(move || {
        let request = ReviewRequest {
            candidates: &report.candidates,
            provider: settings.ai_provider,
            fallback: settings.ai_fallback,
            timeout: Duration::from_secs(settings.ai_timeout_secs),
            now_ms: now_ms(),
        };
        let outcome = run_review(&request, &CliRunner::default(), &cancel);
        let state = handle.state::<AppState>();
        for attempt in &outcome.attempts {
            history::audit(state.data_dir(), now_ms(), &AuditEvent::ai_review(started_at_ms, attempt, &outcome.state));
        }
        let updated = state.apply_ai_review(started_at_ms, outcome.state, &outcome.reviews);
        {
            let ai = handle.state::<AiState>();
            let mut running = lock(&ai.running);
            if running.as_ref().is_some_and(|(id, _)| *id == started_at_ms) {
                *running = None;
            }
        }
        emit(&handle, updated);
    });
    if spawned.is_err() {
        let failed = AiReviewState {
            status: AiStatus::Unavailable,
            reason: Some("Não foi possível iniciar a revisão por IA.".to_string()),
            ..AiReviewState::default()
        };
        emit(app, state.apply_ai_review(started_at_ms, failed, &Default::default()));
    }
}

/// "Tentar de novo" (AC-17): a mesma lista volta para "IA analisando" e a revisão roda outra vez
/// com o provedor e o prazo das configurações de agora. A tela segue só os eventos: o "analisando"
/// e a resposta chegam por `ai-review-updated`, na ordem em que acontecem.
pub fn retry(app: &AppHandle, started_at_ms: i64) -> Result<(), String> {
    let state = app.state::<AppState>();
    let settings = state.settings();
    if settings.ai_provider == AiProvider::None {
        return Err("A revisão por IA está desligada em Configurações.".to_string());
    }
    let is_running = lock(&app.state::<AiState>().running).as_ref().is_some_and(|(id, _)| *id == started_at_ms);
    if is_running {
        return Err(RETRY_BUSY.to_string());
    }
    let report = state
        .restart_ai_review(started_at_ms, AiReviewState::pending(settings.ai_provider))
        .ok_or_else(|| "Esta lista não está mais disponível. Analise de novo.".to_string())?;
    emit(app, Some(report));
    start(app, started_at_ms);
    Ok(())
}
