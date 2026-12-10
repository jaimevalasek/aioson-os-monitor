//! IA conselheira (CAP-ai-advisor, AC-PG-40 a AC-PG-43, RULE-04):
//!
//! - **Quando:** com a pressão alta 30 s depois do degrau 1 (ou do início do episódio, se o freio
//!   não teve alvo) e abaixo da emergência, uma chamada por episódio. Na emergência, nenhuma chamada
//!   nova (BR-08), e a que estiver em curso é cancelada e a resposta descartada (BR-26).
//! - **Como:** o retrato de [`advice::snapshot`] vai ao provedor das Configurações (Claude Code ou
//!   Codex, com o outro como reserva) por [`crate::ai::provider`], sem sessão gravada, sem
//!   ferramentas e com o prazo da IA. A chamada roda numa thread própria: o laço de 2 s não espera.
//! - **Depois:** cada ação passa por [`advice::judge`] na leitura de agora. O que o modo permite
//!   roda pela escada como "sugerido pela IA"; o resto vira proposta com botão; o descartado vai
//!   para a auditoria com o motivo. Os guias só aparecem.
//! - **Só regras:** IA desligada, sem provedor, com erro ou fora do tempo: a escada segue sozinha e
//!   a Saúde mostra "só regras" com o motivo (AC-PG-43).
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use super::advice::{self, Advice, AdvisorAction, Guide, JudgeContext, Verdict, emergency_declared};
use super::alerts::{MODE_AWAY, MODE_PRESENT, Reading};
use super::classify::Classification;
use super::config::PressureConfig;
use super::ladder::{LadderEvent, TreeRef};
use super::trees::{OutsideGroup, WorkTree};
use crate::ai::provider::{AiRunner, ProviderFailure};
use crate::ai::response::{self, ResponseError};
use crate::ai::{self, Attempt};
use crate::app_state::lock;
use crate::history::{PressureAudit, PressureAuditKind};
use crate::i18n::{t, t_with};
use crate::settings::AiProvider;

/// A IA espera 30 s depois do degrau 1: os reflexos agem primeiro (F7).
pub const ADVISOR_DELAY_MS: u64 = 30_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AdvisorStatus {
    /// Desligada nas Configurações de pressão ou sem provedor: só regras.
    #[default]
    Off,
    /// Ligada, esperando a pressão e os 30 s depois do freio.
    Idle,
    /// Chamada em curso.
    Running,
    /// Respondeu e o app validou.
    Done,
    /// Erro, resposta fora do schema ou fora do tempo: só regras.
    Unavailable,
    /// A emergência cancelou a chamada: só regras.
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AdviceOutcome {
    /// Rodou pela escada: "sugerido pela IA".
    Executed,
    /// Espera o dono: proposta com botão.
    Proposed,
    Discarded,
}

/// Uma ação da IA como a escada a mostra.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdviceItem {
    /// `None` quando a IA pediu algo fora da lista.
    pub action: Option<AdvisorAction>,
    pub tree: TreeRef,
    pub explanation: String,
    pub outcome: AdviceOutcome,
    /// Por que foi descartada.
    pub reason: Option<String>,
}

/// A IA conselheira na Saúde.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdvisorView {
    pub status: AdvisorStatus,
    /// O provedor chamado agora ou o que respondeu.
    pub provider: Option<AiProvider>,
    /// Por que está em "só regras".
    pub reason: Option<String>,
    /// Quando a chamada começou ou respondeu.
    pub at_ms: Option<u64>,
    pub summary: Option<String>,
    pub items: Vec<AdviceItem>,
    pub guides: Vec<Guide>,
}

/// O provedor, a reserva e o prazo, das Configurações (as mesmas da revisão de disco).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiChoice {
    pub provider: AiProvider,
    pub fallback: bool,
    pub timeout: Duration,
}

/// Uma leitura para a conselheira.
pub struct AdvisorInput<'a> {
    pub now_ms: u64,
    /// `None` quando a leitura de memória e CPU falhou.
    pub classification: Option<Classification>,
    /// `None` quando a leitura dos processos falhou: nada novo acontece (RULE-13).
    pub trees: Option<&'a [WorkTree]>,
    pub outside: &'a [OutsideGroup],
    pub reading: Reading,
    pub config: &'a PressureConfig,
    pub ai: AiChoice,
    pub away_mode: bool,
    /// Quando o degrau 1 agiu sozinho neste episódio.
    pub step1_at_ms: Option<u64>,
}

/// As mãos da escada: o que a IA escolheu e o app validou roda pelos mesmos caminhos do dono e da
/// regra, com as mesmas conferências e o diário.
pub trait AdviceHands {
    fn brake(&mut self, tree_id: &str) -> Result<Vec<LadderEvent>, String>;
    fn pause(&mut self, tree_id: &str) -> Result<Vec<LadderEvent>, String>;
    fn kill_stale(&mut self, tree_id: &str) -> Result<Vec<LadderEvent>, String>;
}

/// O que uma leitura da conselheira produziu: eventos da escada e linhas de auditoria.
#[derive(Debug, Default)]
pub struct AdvisorOutput {
    pub events: Vec<LadderEvent>,
    pub audits: Vec<PressureAudit>,
}

/// O resultado de uma chamada, com todas as tentativas.
#[derive(Debug, Clone)]
pub struct CallOutcome {
    pub provider: Option<AiProvider>,
    pub advice: Result<Advice, String>,
    pub attempts: Vec<Attempt>,
    pub duration_ms: u64,
}

/// Chama os provedores na ordem até um responder dentro do schema, no prazo da chamada inteira.
pub fn consult(prompt: &str, choice: &AiChoice, runner: &dyn AiRunner, cancel: &AtomicBool) -> CallOutcome {
    let started = Instant::now();
    let deadline = started + choice.timeout;
    let mut attempts = Vec::new();
    for provider in ai::provider_order(choice.provider, choice.fallback) {
        let attempt_started = Instant::now();
        let result = if Instant::now() >= deadline { Err(ProviderFailure::TimedOut) } else { runner.run(provider, prompt, deadline, cancel) };
        let mut attempt = Attempt { provider, duration_ms: 0, usage: None, tool_calls: 0, failure: None };
        let advice = match result {
            Err(failure) => {
                attempt.failure = Some(ai::failure_text(provider, &failure, choice.timeout));
                None
            }
            Ok(stdout) => match response::parse(provider, &stdout) {
                Err(error) => {
                    if let ResponseError::ToolCall(count) = error {
                        attempt.tool_calls = count;
                    }
                    attempt.failure = Some(ai::response_failure_text(provider, &error));
                    None
                }
                Ok(parsed) => {
                    attempt.usage = Some(parsed.usage.clone());
                    match advice::validate(&parsed.structured) {
                        Ok(advice) => Some(advice),
                        Err(error) => {
                            attempt.failure = Some(ai::response_failure_text(provider, &error));
                            None
                        }
                    }
                }
            },
        };
        attempt.duration_ms = attempt_started.elapsed().as_millis() as u64;
        attempts.push(attempt);
        if let Some(advice) = advice {
            return CallOutcome { provider: Some(provider), advice: Ok(advice), attempts, duration_ms: started.elapsed().as_millis() as u64 };
        }
        if cancel.load(Ordering::SeqCst) {
            break;
        }
    }
    let reason = ai::unavailable_reason(&attempts);
    CallOutcome { provider: None, advice: Err(reason), attempts, duration_ms: started.elapsed().as_millis() as u64 }
}

/// A chamada em curso: o sinal que a cancela e onde a thread deixa o resultado.
struct Running {
    cancel: Arc<AtomicBool>,
    slot: Arc<Mutex<Option<CallOutcome>>>,
    /// Id curto do retrato → id da árvore.
    ids: HashMap<String, String>,
    /// Id curto → a árvore como o retrato a nomeou.
    names: HashMap<String, TreeRef>,
}

pub struct Advisor {
    runner: Arc<dyn AiRunner + Send + Sync>,
    episode: Option<u64>,
    /// Já chamou neste episódio: no máximo uma vez.
    called: bool,
    running: Option<Running>,
    view: AdvisorView,
}

fn off_reason(input: &AdvisorInput<'_>) -> Option<String> {
    if !input.config.ai_advisor {
        Some(t("advisor_be.off.disabled"))
    } else if input.ai.provider == AiProvider::None {
        Some(t("advisor_be.off.no_ai"))
    } else {
        None
    }
}

fn seconds(ms: u64) -> String {
    format!("{} s", (ms as f64 / 1000.0).round() as u64)
}

impl Advisor {
    pub fn new(runner: Arc<dyn AiRunner + Send + Sync>) -> Self {
        Self { runner, episode: None, called: false, running: None, view: AdvisorView::default() }
    }

    pub fn view(&self) -> AdvisorView {
        self.view.clone()
    }

    /// O sinal da chamada em curso, para a saída do app cancelar a CLI.
    pub fn cancel_flag(&self) -> Option<Arc<AtomicBool>> {
        self.running.as_ref().map(|running| Arc::clone(&running.cancel))
    }

    fn cancel(&mut self) -> bool {
        match self.running.take() {
            Some(running) => {
                running.cancel.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    /// Uma leitura: episódio, interruptor, emergência, resultado da chamada e o gatilho.
    pub fn follow(&mut self, input: &AdvisorInput<'_>, hands: &mut dyn AdviceHands) -> AdvisorOutput {
        let mut out = AdvisorOutput::default();
        if let Some(classification) = input.classification {
            let episode = classification.episode_started_at_ms;
            if episode != self.episode {
                // Episódio novo ou terminado: a chamada do anterior não vale mais.
                self.cancel();
                self.episode = episode;
                self.called = false;
                self.view = AdvisorView { status: AdvisorStatus::Idle, ..AdvisorView::default() };
            }
        }
        if let Some(reason) = off_reason(input) {
            self.cancel();
            self.view = AdvisorView { status: AdvisorStatus::Off, reason: Some(reason), ..AdvisorView::default() };
            return out;
        }
        if self.view.status == AdvisorStatus::Off {
            self.view = AdvisorView { status: AdvisorStatus::Idle, ..AdvisorView::default() };
        }
        if input.classification.is_some_and(emergency_declared) {
            if self.cancel() {
                let reason = t("advisor_be.cancelled");
                out.audits.push(self.audit(PressureAuditKind::AiCancelled, None, input, reason.clone()));
                self.view = AdvisorView { status: AdvisorStatus::Cancelled, reason: Some(reason), at_ms: Some(input.now_ms), ..AdvisorView::default() };
            }
            return out;
        }
        if self.running.is_some() {
            self.collect(input, hands, &mut out);
        } else if self.is_due(input) {
            self.start(input);
        }
        self.prune(input);
        out
    }

    fn is_due(&self, input: &AdvisorInput<'_>) -> bool {
        let Some(classification) = input.classification else { return false };
        let Some(episode) = classification.episode_started_at_ms else { return false };
        let since = input.step1_at_ms.unwrap_or(episode).max(episode);
        !self.called && classification.is_pressured() && input.trees.is_some() && input.now_ms >= since + ADVISOR_DELAY_MS
    }

    fn start(&mut self, input: &AdvisorInput<'_>) {
        let (Some(classification), Some(trees)) = (input.classification, input.trees) else { return };
        self.called = true;
        let snapshot = advice::snapshot(trees, input.outside, classification, input.reading, input.config, input.away_mode);
        let names = snapshot
            .ids
            .iter()
            .filter_map(|(short, id)| trees.iter().find(|tree| &tree.id == id).map(|tree| (short.clone(), TreeRef::from(tree))))
            .collect();
        let prompt = advice::prompt(&snapshot);
        let cancel = Arc::new(AtomicBool::new(false));
        let slot = Arc::new(Mutex::new(None));
        let (thread_cancel, thread_slot, runner, choice) = (Arc::clone(&cancel), Arc::clone(&slot), Arc::clone(&self.runner), input.ai);
        let spawned = thread::Builder::new().name("pressure-advisor".into()).spawn(move || {
            let outcome = consult(&prompt, &choice, runner.as_ref(), &thread_cancel);
            *lock(&thread_slot) = Some(outcome);
        });
        let provider = ai::provider_order(input.ai.provider, input.ai.fallback).first().copied();
        if spawned.is_err() {
            self.view = AdvisorView {
                status: AdvisorStatus::Unavailable,
                reason: Some(t("advisor_be.start_failed")),
                at_ms: Some(input.now_ms),
                ..AdvisorView::default()
            };
            return;
        }
        self.running = Some(Running { cancel, slot, ids: snapshot.ids, names });
        self.view = AdvisorView { status: AdvisorStatus::Running, provider, at_ms: Some(input.now_ms), ..AdvisorView::default() };
    }

    /// A resposta chegou: valida na leitura de agora e age. Sem leitura boa, espera a próxima.
    fn collect(&mut self, input: &AdvisorInput<'_>, hands: &mut dyn AdviceHands, out: &mut AdvisorOutput) {
        let (Some(classification), Some(trees)) = (input.classification, input.trees) else { return };
        let outcome = {
            let Some(running) = self.running.as_ref() else { return };
            let Some(outcome) = lock(&running.slot).take() else { return };
            outcome
        };
        let running = self.running.take().expect("running call");
        let advice = match outcome.advice {
            Err(reason) => {
                out.audits.push(self.audit(PressureAuditKind::AiCall, None, input, t_with("advisor_be.audit.no_answer", &[("reason", &reason)])));
                self.view = AdvisorView { status: AdvisorStatus::Unavailable, reason: Some(reason), at_ms: Some(input.now_ms), ..AdvisorView::default() };
                return;
            }
            Ok(advice) => advice,
        };
        let provider = outcome.provider;
        let name = provider.map(|p| ai::provider_name(p).to_string()).unwrap_or_else(|| t("advisor_be.ai_fallback_name"));
        let tokens = outcome
            .attempts
            .last()
            .and_then(|a| a.usage.as_ref())
            .map(|u| t_with("advisor_be.audit.tokens", &[("input", &(u.input_tokens + u.cached_input_tokens)), ("output", &u.output_tokens)]))
            .unwrap_or_default();
        out.audits.push(self.audit(
            PressureAuditKind::AiCall,
            None,
            input,
            t_with(
                "advisor_be.audit.answered",
                &[
                    ("name", &name),
                    ("secs", &seconds(outcome.duration_ms)),
                    ("actions", &(advice.actions.len() + advice.rejected.len())),
                    ("guides", &advice.guides.len()),
                    ("tokens", &tokens),
                ],
            ),
        ));
        let ctx = JudgeContext { trees, classification, config: input.config, away_mode: input.away_mode };
        let mut items = Vec::new();
        let mut seen: HashSet<(AdvisorAction, String)> = HashSet::new();
        for rejected in &advice.rejected {
            let tree = running.names.get(&rejected.target).cloned().unwrap_or_else(|| unknown_tree(&rejected.target));
            items.push(self.discard(input, out, None, tree, String::new(), rejected.reason.clone()));
        }
        for proposed in &advice.actions {
            let tree_ref = running.names.get(&proposed.target).cloned().unwrap_or_else(|| unknown_tree(&proposed.target));
            let Some(action) = proposed.action else {
                let reason = t_with("advisor_be.discard.off_list", &[("action", &proposed.action_text)]);
                items.push(self.discard(input, out, None, tree_ref, proposed.explanation.clone(), reason));
                continue;
            };
            let Some(tree_id) = running.ids.get(&proposed.target) else {
                items.push(self.discard(input, out, Some(action), tree_ref, proposed.explanation.clone(), t("advisor_be.discard.target_outside")));
                continue;
            };
            if !seen.insert((action, tree_id.clone())) {
                items.push(self.discard(input, out, Some(action), tree_ref, proposed.explanation.clone(), t("advisor_be.discard.repeated")));
                continue;
            }
            let current = trees.iter().find(|tree| &tree.id == tree_id);
            let item = match advice::judge(action, current, &ctx) {
                Verdict::Discard(reason) => self.discard(input, out, Some(action), tree_ref, proposed.explanation.clone(), reason),
                Verdict::Propose => {
                    let audit = self.audit(PressureAuditKind::AiProposal, Some(&tree_ref), input, proposed.explanation.clone());
                    out.audits.push(audit);
                    AdviceItem { action: Some(action), tree: tree_ref, explanation: proposed.explanation.clone(), outcome: AdviceOutcome::Proposed, reason: None }
                }
                Verdict::Run => {
                    let result = match action {
                        AdvisorAction::Brake => hands.brake(tree_id),
                        AdvisorAction::Pause => hands.pause(tree_id),
                        AdvisorAction::KillStale => hands.kill_stale(tree_id),
                    };
                    match result {
                        Ok(events) => {
                            out.events.extend(events);
                            AdviceItem { action: Some(action), tree: tree_ref, explanation: proposed.explanation.clone(), outcome: AdviceOutcome::Executed, reason: None }
                        }
                        Err(reason) => self.discard(input, out, Some(action), tree_ref, proposed.explanation.clone(), reason),
                    }
                }
            };
            items.push(item);
        }
        self.view = AdvisorView {
            status: AdvisorStatus::Done,
            provider,
            reason: None,
            at_ms: Some(input.now_ms),
            summary: (!advice.summary.is_empty()).then_some(advice.summary),
            items,
            guides: advice.guides,
        };
    }

    fn discard(&self, input: &AdvisorInput<'_>, out: &mut AdvisorOutput, action: Option<AdvisorAction>, tree: TreeRef, explanation: String, reason: String) -> AdviceItem {
        out.audits.push(self.audit(PressureAuditKind::AiDiscarded, Some(&tree), input, reason.clone()));
        AdviceItem { action, tree, explanation, outcome: AdviceOutcome::Discarded, reason: Some(reason) }
    }

    /// Uma proposta cujo alvo terminou ou já foi pausado sai da lista.
    fn prune(&mut self, input: &AdvisorInput<'_>) {
        let Some(trees) = input.trees else { return };
        self.view.items.retain(|item| {
            item.outcome != AdviceOutcome::Proposed
                || trees.iter().any(|tree| tree.id == item.tree.id && !(item.action == Some(AdvisorAction::Pause) && tree.paused_until_ms.is_some()))
        });
    }

    fn audit(&self, kind: PressureAuditKind, tree: Option<&TreeRef>, input: &AdvisorInput<'_>, reason: String) -> PressureAudit {
        PressureAudit {
            action: kind,
            tree: tree.map(|t| t.label.clone()).unwrap_or_default(),
            project: tree.map(|t| t.project.clone()).unwrap_or_default(),
            tree_id: tree.map(|t| t.id.clone()).unwrap_or_default(),
            metric: None,
            threshold_pct: None,
            mode: if input.away_mode { MODE_AWAY } else { MODE_PRESENT }.to_string(),
            decided_by: "ai".to_string(),
            memory_before_pct: input.reading.memory_pct,
            cpu_before_pct: input.reading.cpu_pct,
            memory_after_pct: None,
            cpu_after_pct: None,
            reason: Some(reason),
            freed_bytes: None,
            stale_kind: None,
        }
    }
}

fn unknown_tree(target: &str) -> TreeRef {
    TreeRef { id: String::new(), label: target.to_string(), project: String::new() }
}
