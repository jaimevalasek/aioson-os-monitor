//! Resposta da CLI (AC-15, AC-16, AC-18): lê a saída do Claude Code (`--output-format json`) ou do
//! Codex (`--json`), descarta a resposta que registrou chamada de ferramenta, valida o schema entrada
//! por entrada e aplica a RULE-02 em cada item.
use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

use super::payload::Payload;
use super::{AiReview, Recommendation, Risk, clamp};
use crate::scan::Candidate;
use crate::settings::AiProvider;

/// Textos maiores que isso não passam no schema (o pedido é de até 200 e 120 caracteres).
pub const MAX_EXPLANATION_CHARS: usize = 600;
pub const MAX_REGEN_COST_CHARS: usize = 400;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    /// Custo informado pela CLI (só o Claude Code informa).
    pub cost_usd: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResponseError {
    /// A saída não é o JSON esperado da CLI.
    Unreadable,
    /// A CLI terminou com erro (ex.: sem login).
    Cli(String),
    /// A resposta registrou chamadas de ferramenta: descartada inteira (RULE-07).
    ToolCall(usize),
    /// O JSON estruturado não segue o schema.
    Schema(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedOutput {
    pub structured: Value,
    pub usage: TokenUsage,
}

fn count(value: &Value, pointer: &str) -> u64 {
    value.pointer(pointer).and_then(Value::as_u64).unwrap_or(0)
}

fn short(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    line.chars().take(160).collect()
}

/// Saída de `claude -p --output-format json --json-schema …`: um objeto com `structured_output`.
/// A resposta estruturada usa a ferramenta interna da própria CLI; chamadas de ferramenta de verdade
/// aparecem como negações de permissão, buscas e leituras do servidor ou subagentes.
pub fn parse_claude(stdout: &str) -> Result<ParsedOutput, ResponseError> {
    let value: Value = serde_json::from_str(stdout.trim()).map_err(|_| ResponseError::Unreadable)?;
    if value.get("is_error").and_then(Value::as_bool).unwrap_or(false)
        || value.get("subtype").and_then(Value::as_str).is_some_and(|s| s != "success")
    {
        let detail = value.get("result").and_then(Value::as_str).unwrap_or_default();
        return Err(ResponseError::Cli(short(detail)));
    }
    let tool_calls = value.get("permission_denials").and_then(Value::as_array).map_or(0, Vec::len) as u64
        + count(&value, "/usage/server_tool_use/web_search_requests")
        + count(&value, "/usage/server_tool_use/web_fetch_requests")
        + count(&value, "/subagent_stats/spawned");
    if tool_calls > 0 {
        return Err(ResponseError::ToolCall(tool_calls as usize));
    }
    let structured = match value.get("structured_output") {
        Some(structured) if structured.is_object() => structured.clone(),
        _ => value
            .get("result")
            .and_then(Value::as_str)
            .and_then(|text| serde_json::from_str(text).ok())
            .ok_or(ResponseError::Unreadable)?,
    };
    let usage = TokenUsage {
        input_tokens: count(&value, "/usage/input_tokens") + count(&value, "/usage/cache_creation_input_tokens"),
        cached_input_tokens: count(&value, "/usage/cache_read_input_tokens"),
        output_tokens: count(&value, "/usage/output_tokens"),
        cost_usd: value.get("total_cost_usd").and_then(Value::as_f64),
    };
    Ok(ParsedOutput { structured, usage })
}

/// Itens do Codex que não são chamada de ferramenta.
const CODEX_PLAIN_ITEMS: &[&str] = &["agent_message", "reasoning"];

/// Saída de `codex exec --json …`: eventos JSONL; a resposta é a última `agent_message`. Qualquer
/// item de outro tipo (comando, arquivo, MCP, busca) é chamada de ferramenta.
pub fn parse_codex(stdout: &str) -> Result<ParsedOutput, ResponseError> {
    let mut message: Option<String> = None;
    let mut usage = TokenUsage::default();
    let mut tool_items: Vec<String> = Vec::new();
    let mut saw_event = false;
    for line in stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(event) = serde_json::from_str::<Value>(line) else { continue };
        saw_event = true;
        let kind = event.get("type").and_then(Value::as_str).unwrap_or_default();
        match kind {
            "item.started" | "item.updated" | "item.completed" => {
                let item = event.get("item").cloned().unwrap_or(Value::Null);
                let item_type = item.get("type").and_then(Value::as_str).unwrap_or_default();
                if !CODEX_PLAIN_ITEMS.contains(&item_type) {
                    let id = item.get("id").and_then(Value::as_str).unwrap_or(item_type).to_string();
                    if !tool_items.contains(&id) {
                        tool_items.push(id);
                    }
                } else if kind == "item.completed" && item_type == "agent_message" {
                    message = item.get("text").and_then(Value::as_str).map(str::to_string);
                }
            }
            "turn.completed" => {
                usage.input_tokens += count(&event, "/usage/input_tokens");
                usage.cached_input_tokens += count(&event, "/usage/cached_input_tokens");
                usage.output_tokens += count(&event, "/usage/output_tokens");
            }
            "turn.failed" | "error" => {
                let detail = event
                    .pointer("/error/message")
                    .or_else(|| event.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                return Err(ResponseError::Cli(short(detail)));
            }
            _ => {}
        }
    }
    if !tool_items.is_empty() {
        return Err(ResponseError::ToolCall(tool_items.len()));
    }
    if !saw_event {
        return Err(ResponseError::Unreadable);
    }
    let structured = message
        .and_then(|text| serde_json::from_str(text.trim()).ok())
        .ok_or(ResponseError::Unreadable)?;
    Ok(ParsedOutput { structured, usage })
}

pub fn parse(provider: AiProvider, stdout: &str) -> Result<ParsedOutput, ResponseError> {
    match provider {
        AiProvider::Codex => parse_codex(stdout),
        _ => parse_claude(stdout),
    }
}

/// Uma entrada da resposta que passou no schema.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewEntry {
    pub target: String,
    pub risk: Risk,
    pub explanation: String,
    pub regenerable: bool,
    pub regen_cost: String,
    pub recommendation: Recommendation,
}

impl ReviewEntry {
    fn is_valid(&self) -> bool {
        let explanation = self.explanation.trim();
        let cost = self.regen_cost.trim();
        !self.target.trim().is_empty()
            && !explanation.is_empty()
            && explanation.chars().count() <= MAX_EXPLANATION_CHARS
            && !cost.is_empty()
            && cost.chars().count() <= MAX_REGEN_COST_CHARS
    }
}

/// Valida o JSON estruturado (AC-15): objeto com `reviews`; uma entrada fora do schema é
/// descartada sozinha e o item dela fica com o texto fixo da regra. Sem nenhuma entrada válida, a
/// resposta inteira é inválida.
pub fn validate(structured: &Value) -> Result<Vec<ReviewEntry>, ResponseError> {
    let object = structured.as_object().ok_or_else(|| ResponseError::Schema("a resposta não é um objeto".into()))?;
    if object.keys().any(|key| key != "reviews") {
        return Err(ResponseError::Schema("campo fora do schema".into()));
    }
    let entries = object
        .get("reviews")
        .and_then(Value::as_array)
        .ok_or_else(|| ResponseError::Schema("sem a lista reviews".into()))?;
    let valid: Vec<ReviewEntry> = entries
        .iter()
        .filter_map(|entry| serde_json::from_value::<ReviewEntry>(entry.clone()).ok())
        .filter(ReviewEntry::is_valid)
        .map(|entry| ReviewEntry {
            explanation: entry.explanation.trim().to_string(),
            regen_cost: entry.regen_cost.trim().to_string(),
            ..entry
        })
        .collect();
    if valid.is_empty() {
        return Err(ResponseError::Schema("nenhuma entrada válida".into()));
    }
    Ok(valid)
}

/// Liga as entradas aos candidatos: a do grupo vale para todos os itens dele e a do item, quando
/// existe, vale por cima. Aplica a RULE-02 (a promoção é ignorada) e ignora alvos desconhecidos.
pub fn resolve(provider: AiProvider, entries: &[ReviewEntry], payload: &Payload, candidates: &[Candidate]) -> HashMap<String, AiReview> {
    let mut chosen: HashMap<&str, &ReviewEntry> = HashMap::new();
    for entry in entries {
        if let Some(ids) = payload.group_ids.get(entry.target.trim()) {
            for id in ids {
                chosen.entry(id.as_str()).or_insert(entry);
            }
        }
    }
    for entry in entries {
        if let Some(id) = payload.item_ids.get(entry.target.trim()) {
            chosen.insert(id.as_str(), entry);
        }
    }
    let mut reviews = HashMap::new();
    for candidate in candidates {
        let Some(entry) = chosen.get(candidate.id.as_str()) else { continue };
        let Some(applied) = clamp(candidate.rule_category, entry.recommendation, candidate.can_quarantine()) else { continue };
        reviews.insert(
            candidate.id.clone(),
            AiReview {
                provider,
                risk: entry.risk,
                explanation: entry.explanation.clone(),
                regenerable: entry.regenerable,
                regen_cost: entry.regen_cost.clone(),
                suggested: entry.recommendation,
                applied,
            },
        );
    }
    reviews
}
