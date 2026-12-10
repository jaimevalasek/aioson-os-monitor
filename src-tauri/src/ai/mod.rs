//! Revisão por IA (CAP-ai-review): o Claude Code ou o Codex lê só os metadados dos candidatos
//! (RULE-07) e devolve risco, explicação, custo de regenerar e recomendação de cada item. A IA só
//! rebaixa (apagar → quarentena → manter) e nunca promove nem executa nada (RULE-02).
pub mod payload;
pub mod provider;
pub mod response;
pub mod service;

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::i18n;
use crate::scan::Candidate;
use crate::scan::catalog::Category;
use crate::settings::AiProvider;
use provider::{AiRunner, ProviderFailure};
use response::{ResponseError, TokenUsage};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Recommendation {
    Delete,
    Quarantine,
    Keep,
}

/// Revisão de um item, já com a RULE-02 aplicada.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiReview {
    pub provider: AiProvider,
    pub risk: Risk,
    pub explanation: String,
    pub regenerable: bool,
    pub regen_cost: String,
    /// O que a IA recomendou.
    pub suggested: Recommendation,
    /// O que vale: a recomendação da IA, ou a categoria da regra quando a IA tentou promover.
    pub applied: Recommendation,
}

/// RULE-02: a regra define a categoria; a IA pode rebaixar e nunca promover. Um item que só sai
/// por comando oficial ou com elevação não tem quarentena: rebaixar vira manter.
pub fn clamp(rule_category: Category, suggested: Recommendation, can_quarantine: bool) -> Option<Recommendation> {
    use Recommendation::{Delete, Keep, Quarantine};
    match (rule_category, suggested) {
        (Category::Regenerable, Quarantine) if !can_quarantine => Some(Keep),
        (Category::Regenerable, recommendation) => Some(recommendation),
        // Promoção de incerto para apagar: ignorada, o item segue para a quarentena.
        (Category::Uncertain, Delete) => Some(Quarantine),
        (Category::Uncertain, recommendation) => Some(recommendation),
        // Protegidos e operações especiais nunca vão para a IA.
        (Category::Protected | Category::Special, _) => None,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AiStatus {
    /// "IA analisando os metadados…".
    Pending,
    Done,
    /// "Revisão por IA indisponível", com "Tentar de novo".
    Unavailable,
    /// "Sem IA" nas Configurações (ou varredura fora do app): só as regras.
    #[default]
    Off,
}

/// Estado da revisão por IA de um relatório.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiReviewState {
    pub status: AiStatus,
    /// O provedor que respondeu ou, enquanto analisa, o que está sendo chamado.
    pub provider: Option<AiProvider>,
    /// Por que a revisão não veio, para o aviso da tela.
    pub reason: Option<String>,
    pub duration_ms: Option<u64>,
    /// Itens enviados à IA e itens com revisão válida.
    pub sent_count: usize,
    pub reviewed_count: usize,
    /// Itens que não couberam no limite por chamada e ficam com o texto da regra (BR-21).
    pub not_sent_count: usize,
}

impl AiReviewState {
    pub fn pending(provider: AiProvider) -> Self {
        Self { status: AiStatus::Pending, provider: Some(provider), ..Self::default() }
    }
}

pub fn provider_name(provider: AiProvider) -> &'static str {
    match provider {
        AiProvider::Claude => "Claude Code",
        AiProvider::Codex => "Codex",
        AiProvider::None => "sem IA",
    }
}

/// Ordem de tentativa: o escolhido e, com "Se o provedor falhar, tentar o outro", o outro.
pub fn provider_order(chosen: AiProvider, fallback: bool) -> Vec<AiProvider> {
    match (chosen, fallback) {
        (AiProvider::None, _) => Vec::new(),
        (AiProvider::Claude, true) => vec![AiProvider::Claude, AiProvider::Codex],
        (AiProvider::Codex, true) => vec![AiProvider::Codex, AiProvider::Claude],
        (provider, false) => vec![provider],
    }
}

/// Uma chamada a um provedor, para o log de auditoria (tokens) e o aviso da tela.
#[derive(Debug, Clone, PartialEq)]
pub struct Attempt {
    pub provider: AiProvider,
    pub duration_ms: u64,
    pub usage: Option<TokenUsage>,
    pub tool_calls: usize,
    /// `None` quando a resposta foi aceita.
    pub failure: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ReviewOutcome {
    pub state: AiReviewState,
    /// Revisão por id do candidato.
    pub reviews: HashMap<String, AiReview>,
    pub attempts: Vec<Attempt>,
}

/// O que a revisão precisa saber, sem ler o ambiente: os testes montam o seu.
pub struct ReviewRequest<'a> {
    pub candidates: &'a [Candidate],
    pub provider: AiProvider,
    pub fallback: bool,
    /// "Desistir da IA após": vale para a análise inteira, somando as tentativas.
    pub timeout: Duration,
    pub now_ms: i64,
}

pub fn failure_text(provider: AiProvider, failure: &ProviderFailure, timeout: Duration) -> String {
    let name = provider_name(provider);
    match failure {
        ProviderFailure::NotInstalled => i18n::t_with("ai.failure.not_installed", &[("name", &name)]),
        ProviderFailure::TimedOut => i18n::t_with("ai.failure.timed_out", &[("name", &name), ("secs", &timeout.as_secs())]),
        ProviderFailure::Cancelled => i18n::t("ai.failure.cancelled"),
        ProviderFailure::Failed(detail) if detail.is_empty() => i18n::t_with("ai.failure.failed", &[("name", &name)]),
        ProviderFailure::Failed(detail) => i18n::t_with("ai.failure.failed_detail", &[("name", &name), ("detail", detail)]),
    }
}

pub fn response_failure_text(provider: AiProvider, error: &ResponseError) -> String {
    let name = provider_name(provider);
    match error {
        ResponseError::ToolCall(_) => i18n::t_with("ai.failure.tool_call", &[("name", &name)]),
        ResponseError::Cli(detail) => i18n::t_with("ai.failure.cli_error", &[("name", &name), ("detail", detail)]),
        ResponseError::Unreadable | ResponseError::Schema(_) => i18n::t_with("ai.failure.schema", &[("name", &name)]),
    }
}

/// "O Claude Code passou de 120 s sem responder e o Codex não está instalado."
pub fn unavailable_reason(attempts: &[Attempt]) -> String {
    let parts: Vec<&str> = attempts.iter().filter_map(|a| a.failure.as_deref()).collect();
    let sentence = match parts.as_slice() {
        [] => i18n::t("ai.failure.none_answered"),
        [only] => (*only).to_string(),
        [first @ .., last] => i18n::t_with("ai.failure.join", &[("list", &first.join(", ")), ("last", last)]),
    };
    let mut chars = sentence.chars();
    let capitalized = chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default();
    format!("{capitalized}.")
}

/// Roda a revisão: monta o payload, chama os provedores na ordem até o prazo da análise e aplica
/// a RULE-02 na resposta aceita. Nunca falha: sem resposta válida, o estado é `Unavailable`.
pub fn run_review(request: &ReviewRequest<'_>, runner: &dyn AiRunner, cancel: &AtomicBool) -> ReviewOutcome {
    let started = Instant::now();
    let deadline = started + request.timeout;
    let payload = payload::build(request.candidates, request.now_ms);
    let mut state = AiReviewState { sent_count: payload.sent_count, not_sent_count: payload.not_sent_count, ..AiReviewState::default() };
    let order = provider_order(request.provider, request.fallback);
    if order.is_empty() {
        return ReviewOutcome { state, reviews: HashMap::new(), attempts: Vec::new() };
    }
    if payload.sent_count == 0 {
        state.status = AiStatus::Done;
        state.provider = order.first().copied();
        return ReviewOutcome { state, reviews: HashMap::new(), attempts: Vec::new() };
    }
    let prompt = payload::prompt(&payload, request.now_ms);
    let mut attempts = Vec::new();
    for provider in order {
        let attempt_started = Instant::now();
        let result = if Instant::now() >= deadline {
            Err(ProviderFailure::TimedOut)
        } else {
            runner.run(provider, &prompt, deadline, cancel)
        };
        let mut attempt = Attempt { provider, duration_ms: 0, usage: None, tool_calls: 0, failure: None };
        let reviews = match result {
            Err(failure) => {
                attempt.failure = Some(failure_text(provider, &failure, request.timeout));
                None
            }
            Ok(stdout) => match response::parse(provider, &stdout) {
                Err(error) => {
                    if let ResponseError::ToolCall(count) = error {
                        attempt.tool_calls = count;
                    }
                    attempt.failure = Some(response_failure_text(provider, &error));
                    None
                }
                Ok(parsed) => {
                    attempt.usage = Some(parsed.usage.clone());
                    match response::validate(&parsed.structured) {
                        Err(error) => {
                            attempt.failure = Some(response_failure_text(provider, &error));
                            None
                        }
                        Ok(entries) => Some(response::resolve(provider, &entries, &payload, request.candidates)),
                    }
                }
            },
        };
        attempt.duration_ms = attempt_started.elapsed().as_millis() as u64;
        let cancelled = attempt.failure.is_some() && cancel.load(std::sync::atomic::Ordering::SeqCst);
        attempts.push(attempt);
        if let Some(reviews) = reviews {
            state.status = AiStatus::Done;
            state.provider = Some(provider);
            state.duration_ms = Some(started.elapsed().as_millis() as u64);
            state.reviewed_count = reviews.len();
            return ReviewOutcome { state, reviews, attempts };
        }
        if cancelled {
            break;
        }
    }
    state.status = AiStatus::Unavailable;
    state.duration_ms = Some(started.elapsed().as_millis() as u64);
    state.reason = Some(unavailable_reason(&attempts));
    ReviewOutcome { state, reviews: HashMap::new(), attempts }
}
