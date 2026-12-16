//! Revisão por IA (CAP-ai-review): o Claude Code ou o Codex lê só os metadados dos candidatos
//! (RULE-07) e devolve risco, explicação, custo de regenerar e recomendação de cada item. A IA só
//! rebaixa (apagar → quarentena → manter) e nunca promove nem executa nada (RULE-02).
pub mod assessment;
pub mod chat;
pub mod chat_payload;
pub mod comparison;
pub mod consult;
pub mod catalog;
mod catalog_process;
pub mod payload;
pub mod provider;
pub mod response;
pub mod service;
pub mod selection;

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
    /// Why a backup answered or only local rules were used.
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
    pub selection: selection::Selection,
    pub now_ms: i64,
}

fn cli_failure(provider: AiProvider, detail: &str) -> String {
    let message = detail.to_lowercase();
    let key = if ["not logged in", "sem login", "unauthorized", "invalid api key", "authentication"].iter().any(|s| message.contains(s)) {
        "ai.failure.login"
    } else if ["weekly limit", "usage limit", "hit your limit", "rate limit", "rate_limit", "quota", "too many requests"]
        .iter().any(|s| message.contains(s))
    {
        "ai.failure.limited"
    } else if message.contains("model") || message.contains("effort") {
        "ai.failure.rejected"
    } else {
        "ai.failure.failed"
    };
    i18n::t_with(key, &[("name", &provider_name(provider))])
}

pub fn failure_text(provider: AiProvider, failure: &ProviderFailure, timeout: Duration) -> String {
    let name = provider_name(provider);
    match failure {
        ProviderFailure::NotInstalled => i18n::t_with("ai.failure.not_installed", &[("name", &name)]),
        ProviderFailure::TimedOut => i18n::t_with("ai.failure.timed_out", &[("name", &name), ("secs", &timeout.as_secs())]),
        ProviderFailure::Cancelled => i18n::t("ai.failure.cancelled"),
        ProviderFailure::Failed(detail) => cli_failure(provider, detail),
    }
}

pub fn response_failure_text(provider: AiProvider, error: &ResponseError) -> String {
    let name = provider_name(provider);
    match error {
        ResponseError::ToolCall(_) => i18n::t_with("ai.failure.tool_call", &[("name", &name)]),
        ResponseError::Cli(detail) => cli_failure(provider, detail),
        ResponseError::Unreadable | ResponseError::Schema(_) => i18n::t_with("ai.failure.schema", &[("name", &name)]),
    }
}

/// "O Claude Code passou de 120 s sem responder e o Codex não está instalado."
pub fn unavailable_reason(attempts: &[Attempt]) -> String {
    format_reasons(&attempts.iter().filter_map(|a| a.failure.clone()).collect::<Vec<_>>())
}

fn format_reasons(messages: &[String]) -> String {
    let parts: Vec<_> = messages.iter().map(String::as_str).collect();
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
    let payload = payload::build(request.candidates, request.now_ms);
    let mut state = AiReviewState { sent_count: payload.sent_count, not_sent_count: payload.not_sent_count, ..AiReviewState::default() };
    if request.selection.targets.is_empty() {
        return ReviewOutcome { state, reviews: HashMap::new(), attempts: Vec::new() };
    }
    if payload.sent_count == 0 {
        state.status = AiStatus::Done;
        // No call was made, so there is no responding provider.
        return ReviewOutcome { state, reviews: HashMap::new(), attempts: Vec::new() };
    }
    let prompt = payload::prompt(&payload, request.now_ms);
    let result = request.selection.execute(started, runner, &prompt, cancel, |provider, value| {
        let entries = response::validate(value)?;
        Ok(response::resolve(provider, &entries, &payload, request.candidates))
    });
    state.duration_ms = Some(started.elapsed().as_millis() as u64);
    state.reason = result.reason;
    let reviews = if let Some((provider, reviews)) = result.answer {
        state.provider = Some(provider);
        state.status = AiStatus::Done;
        state.reviewed_count = reviews.len();
        reviews
    } else {
        state.status = AiStatus::Unavailable;
        HashMap::new()
    };
    ReviewOutcome { state, reviews, attempts: result.attempts }
}
