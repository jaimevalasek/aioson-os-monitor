//! O que a IA conselheira recebe e devolve (CAP-ai-advisor, RULE-04, RULE-09):
//!
//! - **Retrato:** só metadados da leitura atual: memória, CPU, limiares, modo e as árvores com
//!   comando, projeto, memória, CPU, crescimento, idade e marcas. Nada de linha de comando inteira,
//!   cwd, variáveis nem arquivos; comando, projeto e sessão passam por [`redact::redact_text`].
//!   Cada árvore ganha um id curto (`t1`, `t2`…) que a resposta usa como alvo.
//! - **Schema fechado:** ações só de `brake`, `pause` e `killStale` e guias de configuração para o
//!   episódio, que o app só mostra (AC-PG-42).
//! - **Julgamento:** cada ação é conferida contra o modo, o degrau, o "nunca tocar" e a leitura
//!   atual (o id da árvore carrega PID e horário de criação). O que o modo faz sem confirmação roda;
//!   o resto vira proposta com botão; o que não passa é descartado com o motivo (AC-PG-41).
use std::collections::HashMap;

use serde::Serialize;
use serde_json::{Map, Value};

use super::alerts::Reading;
use super::classify::{Classification, CpuState, MemoryState};
use super::config::PressureConfig;
use super::redact;
use super::relief::{may_pause_or_kill, pause_needs_confirmation};
use super::trees::{OutsideGroup, TreeKind, WorkTree};
use crate::ai::response::ResponseError;
use crate::i18n::{self, t, t_with};

/// Schema da resposta, o mesmo para o `--json-schema` do Claude Code e o `--output-schema` do Codex
/// (no modo estrito do Codex, todo campo é obrigatório e nada fora dele é aceito).
pub const ADVICE_SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["summary","actions","guides"],"properties":{"summary":{"type":"string"},"actions":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["action","target","explanation"],"properties":{"action":{"type":"string","enum":["brake","pause","killStale"]},"target":{"type":"string"},"explanation":{"type":"string"}}}},"guides":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["title","steps","gain"],"properties":{"title":{"type":"string"},"steps":{"type":"array","items":{"type":"string"}},"gain":{"type":"string"}}}}}}"#;

/// O retrato leva as árvores que mais pesam e os maiores grupos de fora do Play.
pub const MAX_TREES: usize = 15;
pub const MAX_OUTSIDE: usize = 5;
/// Limites da resposta: o que passar disso é descartado.
pub const MAX_ACTIONS: usize = 5;
pub const MAX_GUIDES: usize = 3;
pub const MAX_GUIDE_STEPS: usize = 8;
pub const MAX_EXPLANATION_CHARS: usize = 400;
pub const MAX_SUMMARY_CHARS: usize = 400;
pub const MAX_GUIDE_TITLE_CHARS: usize = 120;
pub const MAX_GUIDE_STEP_CHARS: usize = 300;
pub const MAX_GUIDE_GAIN_CHARS: usize = 160;

const MIB: u64 = 1024 * 1024;

/// As ações da lista fechada, cada uma de um degrau.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AdvisorAction {
    /// Degrau 1: prioridade abaixo do normal e Efficiency mode.
    Brake,
    /// Degrau 2: congela o trabalho pesado para o outro terminar.
    Pause,
    /// Degrau 3: encerra um órfão, esquecido ou duplicado.
    KillStale,
}

impl AdvisorAction {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "brake" => Some(Self::Brake),
            "pause" => Some(Self::Pause),
            "killStale" => Some(Self::KillStale),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotTree {
    pub id: String,
    pub command: String,
    pub project: String,
    pub kind: TreeKind,
    pub origin: Option<String>,
    pub memory_mb: u64,
    pub cpu_pct: f64,
    pub growth_mb_per_min: f64,
    pub age_min: u64,
    pub heavy: bool,
    pub build_or_test: bool,
    /// "órfão: …", "esquecido: …" ou "duplicado: …": só esses o degrau 3 encerra.
    pub stale: Option<String>,
    /// Por que nunca é pausada nem encerrada: proteção embutida ou "nunca tocar" do dono.
    pub protected: Option<String>,
    pub braked: bool,
    pub paused: bool,
    /// "rustc.exe ×12".
    pub processes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotOutside {
    pub name: String,
    pub memory_mb: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotThresholds {
    pub attention_pct: u32,
    pub critical_pct: u32,
    pub emergency_pct: u32,
    pub cpu_saturated_pct: u32,
}

/// O retrato enviado à IA.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub memory_pct: Option<f64>,
    pub cpu_pct: Option<f64>,
    pub memory_state: MemoryState,
    pub cpu_state: CpuState,
    pub thresholds: SnapshotThresholds,
    /// "present" (dono no PC) ou "away" (modo ausente).
    pub mode: &'static str,
    pub trees: Vec<SnapshotTree>,
    pub outside_play: Vec<SnapshotOutside>,
    /// Id curto (`t1`) → id da árvore (`{pid}-{criação}`); não vai para a IA.
    #[serde(skip)]
    pub ids: HashMap<String, String>,
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// Proteção da árvore: a embutida (Play, banco, CLI) ou o "nunca tocar" do dono.
fn protection(tree: &WorkTree, config: &PressureConfig) -> Option<String> {
    if let Some(guard) = &tree.guard {
        return Some(guard.clone());
    }
    if tree.kind != TreeKind::Work {
        return Some("não é trabalho".to_string());
    }
    let never = tree.members.iter().any(|m| config.never_touch_for(&m.name, m.exe.as_deref(), m.cwd.as_deref()).is_some());
    never.then(|| "nunca tocar".to_string())
}

/// Monta o retrato da leitura atual (RULE-09: só metadados, sem segredos).
pub fn snapshot(
    trees: &[WorkTree],
    outside: &[OutsideGroup],
    classification: Classification,
    reading: Reading,
    config: &PressureConfig,
    away_mode: bool,
) -> Snapshot {
    let mut heaviest: Vec<&WorkTree> = trees.iter().collect();
    heaviest.sort_by_key(|tree| std::cmp::Reverse(tree.memory_bytes));
    let mut ids = HashMap::new();
    let trees = heaviest
        .into_iter()
        .take(MAX_TREES)
        .enumerate()
        .map(|(index, tree)| {
            let id = format!("t{}", index + 1);
            ids.insert(id.clone(), tree.id.clone());
            SnapshotTree {
                id,
                command: redact::redact_text(&tree.label),
                project: redact::redact_text(&tree.project),
                kind: tree.kind,
                origin: tree.origin.as_deref().map(redact::redact_text),
                memory_mb: tree.memory_bytes / MIB,
                cpu_pct: round1(tree.cpu_pct),
                growth_mb_per_min: round1(tree.growth_mb_per_min),
                age_min: tree.age_secs / 60,
                heavy: tree.is_heavy,
                build_or_test: tree.is_build_or_test,
                stale: tree.stale.as_ref().map(|mark| redact::redact_text(&mark.reason)),
                protected: protection(tree, config),
                braked: tree.brake.is_some(),
                paused: tree.paused_until_ms.is_some(),
                processes: tree.processes.iter().map(|p| redact::redact_text(p)).collect(),
            }
        })
        .collect();
    let mut outside: Vec<&OutsideGroup> = outside.iter().collect();
    outside.sort_by_key(|group| std::cmp::Reverse(group.memory_bytes));
    Snapshot {
        memory_pct: reading.memory_pct.map(round1),
        cpu_pct: reading.cpu_pct.map(round1),
        memory_state: classification.memory,
        cpu_state: classification.cpu,
        thresholds: SnapshotThresholds {
            attention_pct: config.attention_pct,
            critical_pct: config.critical_pct,
            emergency_pct: config.emergency_pct,
            cpu_saturated_pct: config.cpu_saturated_pct,
        },
        mode: if away_mode { "away" } else { "present" },
        trees,
        outside_play: outside
            .into_iter()
            .take(MAX_OUTSIDE)
            .map(|group| SnapshotOutside { name: redact::redact_text(&group.name), memory_mb: group.memory_bytes / MIB })
            .collect(),
        ids,
    }
}

/// O pedido, com o retrato no fim. Vai pela entrada padrão da CLI.
pub fn prompt(snapshot: &Snapshot) -> String {
    let json = serde_json::to_string_pretty(snapshot).unwrap_or_default();
    format!(
        "Você é a IA conselheira do Aioson OS Monitor, um app do Windows que alivia a pressão de memória e CPU \
enquanto agentes de código compilam e testam no AIOSON Play. As regras já agiram (o freio está na árvore \
que mais pesa) e a pressão continua. Escolha, só desta lista fechada, no máximo 3 ações:\n\
- \"brake\": prioridade abaixo do normal e Efficiency mode numa árvore de trabalho. Não perde nada.\n\
- \"pause\": congela uma árvore pesada (heavy=true) para outra pesada terminar. Só com 2 ou mais árvores pesadas.\n\
- \"killStale\": encerra uma árvore marcada em \"stale\" (órfão, esquecido ou duplicado). Nunca trabalho ativo.\n\
Nunca escolha árvores com \"protected\". O \"target\" é o \"id\" da árvore (t1, t2…). Cada \"explanation\" \
diz no idioma {language}, em até 200 caracteres, por que a ação alivia a pressão; nos textos, nomeie as árvores pelo comando e pelo projeto, nunca pelo id.\n\
Em \"guides\", sugira no máximo 2 mudanças de configuração para este episódio que o dono aplica à mão \
(por exemplo, rodar o Playwright com --workers=2): título curto, passos e o ganho estimado. O app não \
aplica nada dos guias.\n\
O app confere cada ação contra o modo, o degrau, a lista \"nunca tocar\" e a leitura atual, e descarta o \
que não passar. Sem ação útil, devolva as listas vazias. Em \"summary\", uma frase sobre o que pesa.\n\
Escreva \"summary\", cada \"explanation\" e os textos de \"guides\" no idioma {language}.\n\
Responda só com o JSON do schema, sem usar ferramentas.\n\n\
Retrato (só metadados):\n{json}\n",
        language = i18n::output_language(),
    )
}

/// Uma ação da resposta que passou no schema; `action` é `None` quando está fora da lista.
#[derive(Debug, Clone, PartialEq)]
pub struct AdviceAction {
    pub action: Option<AdvisorAction>,
    /// O texto que a IA mandou em `action`.
    pub action_text: String,
    pub target: String,
    pub explanation: String,
}

/// Uma entrada que não passou no schema: descartada com o motivo.
#[derive(Debug, Clone, PartialEq)]
pub struct Rejected {
    pub target: String,
    pub reason: String,
}

/// Um guia de configuração para o episódio: o app mostra o passo a passo e não aplica nada.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Guide {
    pub title: String,
    pub steps: Vec<String>,
    pub gain: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Advice {
    pub summary: String,
    pub actions: Vec<AdviceAction>,
    pub rejected: Vec<Rejected>,
    pub guides: Vec<Guide>,
}

fn schema_error(text: &str) -> ResponseError {
    ResponseError::Schema(text.to_string())
}

fn text_within(value: Option<&Value>, max: usize, allow_empty: bool) -> Option<String> {
    let text = value?.as_str()?.trim();
    let ok = (allow_empty || !text.is_empty()) && text.chars().count() <= max;
    ok.then(|| text.to_string())
}

fn has_exactly(object: &Map<String, Value>, keys: &[&str]) -> bool {
    object.len() == keys.len() && keys.iter().all(|key| object.contains_key(*key))
}

fn parse_action(entry: &Value) -> Result<AdviceAction, Rejected> {
    let target = entry.get("target").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    let rejected = |reason: &str| Rejected { target: target.clone(), reason: reason.to_string() };
    let object = entry.as_object().ok_or_else(|| rejected(&t("advisor_be.reject.schema")))?;
    if !has_exactly(object, &["action", "target", "explanation"]) || target.is_empty() {
        return Err(rejected(&t("advisor_be.reject.schema")));
    }
    let action_text = object.get("action").and_then(Value::as_str).ok_or_else(|| rejected(&t("advisor_be.reject.schema")))?.trim().to_string();
    let explanation =
        text_within(object.get("explanation"), MAX_EXPLANATION_CHARS, false).ok_or_else(|| rejected(&t("advisor_be.reject.explanation")))?;
    Ok(AdviceAction { action: AdvisorAction::parse(&action_text), action_text, target, explanation })
}

fn parse_guide(entry: &Value) -> Option<Guide> {
    let object = entry.as_object()?;
    if !has_exactly(object, &["title", "steps", "gain"]) {
        return None;
    }
    let title = text_within(object.get("title"), MAX_GUIDE_TITLE_CHARS, false)?;
    let gain = text_within(object.get("gain"), MAX_GUIDE_GAIN_CHARS, true)?;
    let raw_steps = object.get("steps")?.as_array()?;
    if raw_steps.is_empty() || raw_steps.len() > MAX_GUIDE_STEPS {
        return None;
    }
    let steps: Option<Vec<String>> = raw_steps.iter().map(|step| text_within(Some(step), MAX_GUIDE_STEP_CHARS, false)).collect();
    Some(Guide { title, steps: steps?, gain })
}

/// Valida o JSON estruturado contra o schema fechado. Um objeto fora do schema invalida a resposta
/// inteira (só regras); uma entrada de ação fora do schema é descartada sozinha, com o motivo.
pub fn validate(structured: &Value) -> Result<Advice, ResponseError> {
    let object = structured.as_object().ok_or_else(|| schema_error("a resposta não é um objeto"))?;
    if !has_exactly(object, &["summary", "actions", "guides"]) {
        return Err(schema_error("campos fora do schema"));
    }
    let summary = object.get("summary").and_then(Value::as_str).ok_or_else(|| schema_error("summary não é texto"))?;
    let actions = object.get("actions").and_then(Value::as_array).ok_or_else(|| schema_error("sem a lista actions"))?;
    let guides = object.get("guides").and_then(Value::as_array).ok_or_else(|| schema_error("sem a lista guides"))?;
    let mut advice = Advice { summary: summary.trim().chars().take(MAX_SUMMARY_CHARS).collect(), ..Advice::default() };
    for (index, entry) in actions.iter().enumerate() {
        match parse_action(entry) {
            Ok(_) if index >= MAX_ACTIONS => advice.rejected.push(Rejected {
                target: entry.get("target").and_then(Value::as_str).unwrap_or_default().to_string(),
                reason: t_with("advisor_be.reject.over_limit", &[("max", &MAX_ACTIONS)]),
            }),
            Ok(action) => advice.actions.push(action),
            Err(rejected) => advice.rejected.push(rejected),
        }
    }
    advice.guides = guides.iter().filter_map(parse_guide).take(MAX_GUIDES).collect();
    Ok(advice)
}

/// O que fazer com uma ação validada pelo schema.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// O modo permite sem confirmação: roda como "sugerido pela IA".
    Run,
    /// O modo pede o dono: vira proposta com botão.
    Propose,
    /// Não passou: descartada e registrada com o motivo.
    Discard(String),
}

/// A leitura atual contra a qual a ação é conferida.
pub struct JudgeContext<'a> {
    pub trees: &'a [WorkTree],
    pub classification: Classification,
    pub config: &'a PressureConfig,
    pub away_mode: bool,
}

/// A regra declarou a emergência de memória ou de CPU: nenhuma chamada nova, nenhuma ação da IA.
pub fn emergency_declared(classification: Classification) -> bool {
    classification.memory == MemoryState::Emergency || classification.cpu == CpuState::Emergency
}

/// RULE-04: confere a ação contra o modo, o degrau, o "nunca tocar" e a leitura atual. `tree` é a
/// árvore da leitura atual com o mesmo id (PID e horário de criação) do retrato; `None` quando ela
/// terminou ou o PID passou a outro processo.
pub fn judge(action: AdvisorAction, tree: Option<&WorkTree>, ctx: &JudgeContext<'_>) -> Verdict {
    let Some(tree) = tree else {
        return Verdict::Discard(t("advisor_be.discard.target_changed"));
    };
    if emergency_declared(ctx.classification) {
        return Verdict::Discard(t("advisor_be.discard.emergency"));
    }
    if !ctx.classification.is_pressured() {
        return Verdict::Discard(t("advisor_be.discard.pressure_gone"));
    }
    match action {
        AdvisorAction::Brake => {
            if tree.kind != TreeKind::Work || tree.guard.is_some() {
                Verdict::Discard(t("advisor_be.discard.brake_not_work"))
            } else if tree.brake == Some(super::journal::BrakeLevel::Brake) {
                Verdict::Discard(t("advisor_be.discard.already_braked"))
            } else {
                Verdict::Run
            }
        }
        AdvisorAction::Pause => {
            if let Err(reason) = may_pause_or_kill(tree, ctx.config) {
                return Verdict::Discard(reason);
            }
            let heavy = ctx.trees.iter().filter(|t| t.kind == TreeKind::Work && t.is_heavy).count();
            if !tree.is_heavy || heavy < 2 {
                Verdict::Discard(t("advisor_be.discard.pause_step_up"))
            } else if tree.paused_until_ms.is_some() {
                Verdict::Discard(t("advisor_be.discard.already_paused"))
            } else if ctx.away_mode && !pause_needs_confirmation(true) {
                Verdict::Run
            } else {
                Verdict::Propose
            }
        }
        AdvisorAction::KillStale => {
            if let Err(reason) = may_pause_or_kill(tree, ctx.config) {
                return Verdict::Discard(reason);
            }
            if tree.stale.is_none() {
                Verdict::Discard(t("advisor_be.discard.kill_step_up"))
            } else if ctx.away_mode {
                Verdict::Run
            } else {
                Verdict::Propose
            }
        }
    }
}
