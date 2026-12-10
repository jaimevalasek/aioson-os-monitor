//! Degrau 4: a emergência (Tema 3 do PRD; AC-PG-20 a AC-PG-25; RULE-13, RULE-14).
//!
//! - **Memória:** declarada a emergência, o culpado é o trabalho pesado fora do "nunca tocar" que
//!   mais cresceu no último minuto (com empate ou sem crescimento, o que usa mais memória). Sem
//!   trabalho pesado no Play, nada é encerrado (BR-04).
//! - **Dono presente:** a contagem de 15 s roda aqui, no núcleo, com ou sem janela. Aos 15 s (ou em
//!   "Encerrar agora"), o app confere de novo que a emergência continua e que o alvo é o mesmo
//!   (PID e horário de criação) antes de encerrar; senão, registra o motivo (BR-20). "Cancelar"
//!   desarma e arma de novo em 2 min se a emergência continuar (BR-06).
//! - **Modo ausente:** encerra na hora, depois da mesma conferência sobre a leitura de agora (BR-07).
//! - **Limites:** um alvo por vez, 30 s de espera depois de cada encerramento, no máximo 3 por
//!   episódio; uma recusa tem no máximo mais uma tentativa e não troca de alvo (BR-02, BR-23).
//! - **CPU:** na emergência de CPU, a árvore de trabalho com mais CPU recebe teto de 50% da máquina,
//!   que sai quando a CPU fica 60 s fora da saturação ou em "Desfazer". Só um processo descontrolado
//!   dessa árvore é encerrado, com a mesma contagem e conferência (AC-PG-25).
//! - Sem leitura boa de memória e CPU ou dos processos, nada novo acontece e a contagem é desarmada
//!   (RULE-13, BR-22).
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;

use super::alerts::Reading;
use super::classify::{CPU_EMERGENCY_PCT, Classification, CpuState, MemoryState};
use super::config::PressureConfig;
use super::control::{ProcessControl, ProcessKey};
use super::cpu_cap;
use super::journal::{ActionJournal, CapEntry};
use super::ladder::{Decider, TreeRef};
use super::process_kind::{COMPILERS, RUNNER_LABELS};
use super::relief::{may_pause_or_kill, terminate_members};
use super::trees::{OriginKind, OutsideGroup, TreeKind, TreeMember, WorkTree};
use crate::app_state::lock;
use crate::i18n::{t, t_with};

/// Contagem fixa no MVP: 15 s para "Cancelar".
pub const COUNTDOWN_MS: u64 = 15_000;
/// "Cancelar" arma de novo em 2 min se a emergência continuar.
pub const REARM_AFTER_CANCEL_MS: u64 = 2 * 60_000;
/// Espera depois de um encerramento antes de outra emergência.
pub const COOLDOWN_MS: u64 = 30_000;
pub const MAX_KILLS_PER_EPISODE: u8 = 3;
/// Uma recusa ganha no máximo mais uma tentativa, no mesmo alvo.
pub const MAX_KILL_ATTEMPTS: u8 = 2;
/// Teto de CPU fixo no MVP: 50% da máquina.
pub const CPU_CAP_PCT: u32 = 50;
/// Processo descontrolado: um thread lógico inteiro há 10 min sem ler nem gravar em disco.
pub const RUNAWAY_HOLD_MS: u64 = 10 * 60_000;
/// "Um thread inteiro" com folga de medição.
const RUNAWAY_THREAD_SHARE: f64 = 0.9;
/// "Pressão aliviada." fica na Saúde pelo mesmo prazo do aviso à sessão.
pub const RELIEVED_SHOWN_MS: u64 = 30 * 60_000;
/// A memória "depois" é a última leitura até 10 s depois do encerramento.
const AFTER_WINDOW_MS: u64 = 10_000;
/// Abaixo disso, a árvore "não cresce": vale o desempate pela memória.
const GROWTH_EPSILON_MB: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EmergencyKind {
    Memory,
    Cpu,
}

/// O alvo da emergência: a árvore toda (memória) ou um processo descontrolado dela (CPU).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmergencyTarget {
    pub tree: TreeRef,
    /// O processo descontrolado ("node"); `None` é a árvore toda.
    pub process: Option<String>,
    pub memory_bytes: u64,
    pub growth_mb_per_min: f64,
    /// A sessão de origem ("claude · sessão do aioson-os-monitor"), que recebe o aviso.
    pub origin: Option<String>,
    pub origin_kind: Option<OriginKind>,
    /// Os processos a encerrar, a raiz primeiro.
    #[serde(skip)]
    pub keys: Vec<ProcessKey>,
}

impl EmergencyTarget {
    /// O comando como a contagem o nomeia: o processo ou o rótulo da árvore.
    pub fn name(&self) -> &str {
        self.process.as_deref().unwrap_or(&self.tree.label)
    }

    fn from_tree(tree: &WorkTree) -> Self {
        let mut keys: Vec<ProcessKey> = tree.members.iter().map(|m| m.key).collect();
        keys.sort_by_key(|key| key.pid != tree.root_pid);
        Self {
            tree: TreeRef::from(tree),
            process: None,
            memory_bytes: tree.memory_bytes,
            growth_mb_per_min: tree.growth_mb_per_min,
            origin: tree.origin.clone(),
            origin_kind: tree.origin_kind,
            keys,
        }
    }

    fn from_process(tree: &WorkTree, member: &TreeMember) -> Self {
        Self {
            tree: TreeRef::from(tree),
            process: Some(member.label.clone()),
            memory_bytes: 0,
            growth_mb_per_min: 0.0,
            origin: tree.origin.clone(),
            origin_kind: tree.origin_kind,
            keys: vec![member.key],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CountdownView {
    pub kind: EmergencyKind,
    pub target: EmergencyTarget,
    pub started_at_ms: u64,
    /// Quando o núcleo confere e encerra.
    pub deadline_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelledView {
    pub at_ms: u64,
    pub rearm_at_ms: u64,
    pub target: TreeRef,
}

/// Um encerramento de emergência: o que saiu e a memória antes e depois ("Pressão aliviada.").
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KillView {
    pub kind: EmergencyKind,
    pub target: EmergencyTarget,
    pub at_ms: u64,
    pub decided_by: Decider,
    pub memory_before_pct: Option<f64>,
    pub memory_after_pct: Option<f64>,
    pub cpu_before_pct: Option<f64>,
}

/// Uma conferência que não deixou encerrar, ou uma recusa do Windows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedView {
    pub at_ms: u64,
    pub target: TreeRef,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapView {
    pub tree: TreeRef,
    pub at_ms: u64,
}

/// O degrau 4 como a Saúde, a escada e a janela de aviso o mostram.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmergencyView {
    /// A emergência declarada agora.
    pub kind: Option<EmergencyKind>,
    pub countdown: Option<CountdownView>,
    /// O alvo agora, quando não há contagem ("Alvo agora: …").
    pub culprit: Option<EmergencyTarget>,
    /// Emergência sem nada que o app possa encerrar (BR-04), com o maior consumo de fora do Play.
    pub nothing_to_kill: bool,
    pub outside_top: Option<OutsideGroup>,
    pub cancelled: Option<CancelledView>,
    pub last_kill: Option<KillView>,
    pub skipped: Option<SkippedView>,
    pub refused: Option<SkippedView>,
    pub kills_in_episode: u8,
    pub limit_reached: bool,
    pub cooldown_until_ms: Option<u64>,
    pub cap: Option<CapView>,
}

/// O que aconteceu na emergência: vira auditoria, notificação, janela e aviso à sessão.
#[derive(Debug, Clone, PartialEq)]
pub enum EmergencyEvent {
    CountdownStarted { kind: EmergencyKind, target: EmergencyTarget, deadline_ms: u64 },
    Cancelled { kind: EmergencyKind, target: EmergencyTarget, rearm_at_ms: u64 },
    Killed { kind: EmergencyKind, target: EmergencyTarget, decided_by: Decider, threshold_pct: f64, before: Reading },
    /// A conferência não deixou encerrar (a emergência passou, o alvo mudou ou a leitura falhou).
    Skipped { kind: EmergencyKind, target: EmergencyTarget, decided_by: Decider, reason: String },
    Refused { kind: EmergencyKind, target: EmergencyTarget, reason: String, attempt: u8 },
    LimitReached { kills: u8 },
    Capped { tree: TreeRef, threshold_pct: f64 },
    CapRefused { tree: TreeRef, reason: String },
    /// `decided_by` é o dono no "Desfazer"; a regra quando a CPU sai da saturação.
    Uncapped { tree: TreeRef, decided_by: Decider },
}

/// Uma leitura para a emergência.
pub struct EmergencyInput<'a> {
    pub now_ms: u64,
    /// `None` quando a leitura de memória e CPU falhou.
    pub classification: Option<Classification>,
    pub reading: Reading,
    /// `None` quando a leitura dos processos falhou.
    pub trees: Option<&'a [WorkTree]>,
    pub outside: &'a [OutsideGroup],
    pub config: &'a PressureConfig,
    pub away_mode: bool,
}

#[derive(Debug, Clone)]
struct ActiveCap {
    tree: TreeRef,
    key: ProcessKey,
    job_name: String,
    at_ms: u64,
}

/// O estado da emergência entre leituras.
pub struct Emergency {
    control: Box<dyn ProcessControl>,
    journal: Arc<Mutex<ActionJournal>>,
    halted: Arc<AtomicBool>,
    logical_cpus: f64,
    episode: Option<u64>,
    countdown: Option<CountdownView>,
    cancelled: Option<CancelledView>,
    last_kill: Option<KillView>,
    skipped: Option<SkippedView>,
    refused: Option<SkippedView>,
    /// O alvo recusado no episódio e quantas tentativas ele teve (RULE-14).
    refusal: Option<(String, u8)>,
    kills: u8,
    cooldown_until_ms: Option<u64>,
    cap: Option<ActiveCap>,
    /// "Desfazer" do teto ou recusa do Windows: o teto não volta sozinho neste episódio.
    cap_blocked: bool,
    runaway_since: HashMap<ProcessKey, u64>,
    trees: Vec<WorkTree>,
    outside_top: Option<OutsideGroup>,
    fresh: bool,
    classification: Option<Classification>,
    reading: Reading,
    config: PressureConfig,
    kind: Option<EmergencyKind>,
    culprit: Option<EmergencyTarget>,
}

fn is_compiler_or_runner(member: &TreeMember) -> bool {
    COMPILERS.contains(&member.name.as_str())
        || RUNNER_LABELS.iter().any(|runner| member.label == *runner || member.label.starts_with(&format!("{runner} ")))
}

/// Crescimento arredondado ao MB/min; abaixo de 1 MB/min, "não cresce".
fn growth_rank(tree: &WorkTree) -> i64 {
    if tree.growth_mb_per_min > GROWTH_EPSILON_MB { tree.growth_mb_per_min.round() as i64 } else { 0 }
}

impl Emergency {
    pub fn new(control: Box<dyn ProcessControl>, journal: Arc<Mutex<ActionJournal>>, halted: Arc<AtomicBool>, logical_cpus: usize) -> Self {
        Self {
            control,
            journal,
            halted,
            logical_cpus: logical_cpus.max(1) as f64,
            episode: None,
            countdown: None,
            cancelled: None,
            last_kill: None,
            skipped: None,
            refused: None,
            refusal: None,
            kills: 0,
            cooldown_until_ms: None,
            cap: None,
            cap_blocked: false,
            runaway_since: HashMap::new(),
            trees: Vec::new(),
            outside_top: None,
            fresh: false,
            classification: None,
            reading: Reading::default(),
            config: PressureConfig::default(),
            kind: None,
            culprit: None,
        }
    }

    /// A contagem acaba em `deadline_ms`: o laço acorda nessa hora para conferir e encerrar.
    pub fn deadline_ms(&self) -> Option<u64> {
        self.countdown.as_ref().map(|c| c.deadline_ms)
    }

    /// Uma leitura: episódio, teto de CPU, culpado, contagem e o encerramento na hora certa.
    pub fn follow(&mut self, input: &EmergencyInput<'_>) -> Vec<EmergencyEvent> {
        let now = input.now_ms;
        let mut events = Vec::new();
        self.config = input.config.clone();
        self.classification = input.classification;
        self.reading = input.reading;
        self.outside_top = input.outside.first().cloned();
        if let Some(classification) = input.classification {
            self.follow_episode(classification.episode_started_at_ms);
        }
        self.follow_last_kill(now);
        if let Some(trees) = input.trees {
            self.trees = trees.to_vec();
            self.track_runaway(now);
        }
        self.fresh = input.classification.is_some() && input.trees.is_some();
        let Some(classification) = input.classification else {
            self.disarm(now, &t("emergency_be.disarmed.no_reading"), &mut events);
            self.kind = None;
            self.culprit = None;
            return events;
        };
        if input.trees.is_none() {
            self.disarm(now, &t("emergency_be.disarmed.no_processes"), &mut events);
            self.culprit = None;
            return events;
        }
        self.follow_cap(&classification, now, &mut events);
        self.kind = if classification.memory == MemoryState::Emergency {
            Some(EmergencyKind::Memory)
        } else if classification.cpu == CpuState::Emergency {
            Some(EmergencyKind::Cpu)
        } else {
            None
        };
        let Some(kind) = self.kind else {
            self.disarm(now, &t("emergency_be.disarmed.passed"), &mut events);
            self.culprit = None;
            return events;
        };
        if self.countdown.as_ref().is_some_and(|c| c.kind != kind) {
            self.disarm(now, &t("emergency_be.disarmed.kind_changed"), &mut events);
        }
        self.culprit = self.pick(kind, now);
        if let Some(countdown) = &self.countdown {
            if now >= countdown.deadline_ms {
                self.execute(Decider::Rule, now, &mut events);
            }
            return events;
        }
        if !self.may_start(now) {
            return events;
        }
        if let Some(target) = self.culprit.clone() {
            if input.away_mode {
                // Modo ausente: na hora, e a conferência é a leitura de agora (BR-07).
                self.kill(kind, target, Decider::Rule, now, &mut events);
            } else {
                let deadline_ms = now + COUNTDOWN_MS;
                self.countdown = Some(CountdownView { kind, target: target.clone(), started_at_ms: now, deadline_ms });
                self.cancelled = None;
                events.push(EmergencyEvent::CountdownStarted { kind, target, deadline_ms });
            }
        }
        events
    }

    fn follow_episode(&mut self, episode: Option<u64>) {
        if episode == self.episode {
            return;
        }
        self.episode = episode;
        self.kills = 0;
        self.refusal = None;
        self.refused = None;
        self.skipped = None;
        self.cancelled = None;
        self.cap_blocked = false;
    }

    fn follow_last_kill(&mut self, now: u64) {
        let Some(kill) = self.last_kill.as_mut() else { return };
        let since = now.saturating_sub(kill.at_ms);
        if since > RELIEVED_SHOWN_MS {
            self.last_kill = None;
        } else if since > 0 && since <= AFTER_WINDOW_MS && self.reading.memory_pct.is_some() {
            kill.memory_after_pct = self.reading.memory_pct;
        }
    }

    /// Há quanto tempo cada processo das árvores de trabalho ocupa um thread inteiro sem disco.
    fn track_runaway(&mut self, now: u64) {
        let thread_pct = 100.0 / self.logical_cpus * RUNAWAY_THREAD_SHARE;
        let mut alive = HashSet::new();
        for member in self.trees.iter().filter(|t| t.kind == TreeKind::Work).flat_map(|t| t.members.iter()) {
            alive.insert(member.key);
            let looping = member.cpu_pct >= thread_pct && member.disk_bytes == 0 && !is_compiler_or_runner(member);
            if looping {
                self.runaway_since.entry(member.key).or_insert(now);
            } else {
                self.runaway_since.remove(&member.key);
            }
        }
        self.runaway_since.retain(|key, _| alive.contains(key));
    }

    /// O culpado de agora. Memória: o trabalho pesado permitido que mais cresce (ou o maior). CPU:
    /// o processo descontrolado da árvore com teto. Depois de uma recusa, só o mesmo alvo.
    fn pick(&self, kind: EmergencyKind, now: u64) -> Option<EmergencyTarget> {
        let allowed = |tree: &&WorkTree| tree.kind == TreeKind::Work && may_pause_or_kill(tree, &self.config).is_ok();
        let refused_ok = |tree: &&WorkTree| self.refusal.as_ref().is_none_or(|(id, _)| *id == tree.id);
        match kind {
            EmergencyKind::Memory => self
                .trees
                .iter()
                .filter(|tree| tree.is_heavy)
                .filter(allowed)
                .filter(refused_ok)
                .max_by_key(|tree| (growth_rank(tree), tree.memory_bytes))
                .map(EmergencyTarget::from_tree),
            EmergencyKind::Cpu => {
                let cap = self.cap.as_ref()?;
                let tree = self.trees.iter().filter(allowed).filter(refused_ok).find(|tree| tree.id == cap.tree.id)?;
                tree.members
                    .iter()
                    .filter(|m| self.runaway_since.get(&m.key).is_some_and(|since| now.saturating_sub(*since) >= RUNAWAY_HOLD_MS))
                    .max_by(|a, b| a.cpu_pct.total_cmp(&b.cpu_pct))
                    .map(|member| EmergencyTarget::from_process(tree, member))
            }
        }
    }

    /// Uma contagem nova pode começar: abaixo do limite, fora da espera e do rearme, sem recusas
    /// esgotadas e com o app aberto.
    fn may_start(&self, now: u64) -> bool {
        self.kills < MAX_KILLS_PER_EPISODE
            && self.cooldown_until_ms.is_none_or(|until| now >= until)
            && self.cancelled.as_ref().is_none_or(|c| now >= c.rearm_at_ms)
            && self.refusal.as_ref().is_none_or(|(_, attempts)| *attempts < MAX_KILL_ATTEMPTS)
            && !self.halted.load(Ordering::SeqCst)
    }

    fn disarm(&mut self, now: u64, reason: &str, events: &mut Vec<EmergencyEvent>) {
        if let Some(countdown) = self.countdown.take() {
            self.skipped = Some(SkippedView { at_ms: now, target: countdown.target.tree.clone(), reason: reason.to_string() });
            events.push(EmergencyEvent::Skipped {
                kind: countdown.kind,
                target: countdown.target,
                decided_by: Decider::Rule,
                reason: reason.to_string(),
            });
        }
    }

    /// A conferência na hora de encerrar (RULE-13): a mesma emergência, leitura boa e o mesmo alvo
    /// (PID e horário de criação), ainda fora do "nunca tocar".
    fn check(&self, countdown: &CountdownView) -> Result<(), String> {
        if !self.fresh {
            return Err(t("emergency_be.check.no_reading"));
        }
        if self.kind != Some(countdown.kind) {
            return Err(t("emergency_be.check.passed"));
        }
        let target = &countdown.target;
        let tree = self
            .trees
            .iter()
            .find(|tree| tree.id == target.tree.id)
            .ok_or_else(|| t("emergency_be.check.target_changed"))?;
        may_pause_or_kill(tree, &self.config).map_err(|reason| reason.trim_end_matches('.').to_string())?;
        let root = target.keys.first().ok_or_else(|| t("emergency_be.check.target_ended"))?;
        if !tree.members.iter().any(|m| m.key == *root) {
            return Err(t("emergency_be.check.target_changed"));
        }
        Ok(())
    }

    fn execute(&mut self, decided_by: Decider, now: u64, events: &mut Vec<EmergencyEvent>) {
        let Some(countdown) = self.countdown.take() else { return };
        match self.check(&countdown) {
            Ok(()) => {
                let target = self.refreshed(countdown.target);
                self.kill(countdown.kind, target, decided_by, now, events);
            }
            Err(reason) => {
                self.skipped = Some(SkippedView { at_ms: now, target: countdown.target.tree.clone(), reason: reason.clone() });
                events.push(EmergencyEvent::Skipped { kind: countdown.kind, target: countdown.target, decided_by, reason });
            }
        }
    }

    /// A árvore conferida com os processos da leitura de agora: filhos nascidos durante a contagem
    /// também saem. Um processo descontrolado continua sendo só ele.
    fn refreshed(&self, target: EmergencyTarget) -> EmergencyTarget {
        if target.process.is_some() {
            return target;
        }
        match self.trees.iter().find(|tree| tree.id == target.tree.id) {
            Some(tree) => EmergencyTarget { memory_bytes: tree.memory_bytes, ..EmergencyTarget::from_tree(tree) },
            None => target,
        }
    }

    fn threshold(&self, kind: EmergencyKind) -> f64 {
        match kind {
            EmergencyKind::Memory => f64::from(self.config.emergency_pct),
            EmergencyKind::Cpu => CPU_EMERGENCY_PCT,
        }
    }

    fn kill(&mut self, kind: EmergencyKind, target: EmergencyTarget, decided_by: Decider, now: u64, events: &mut Vec<EmergencyEvent>) {
        // Sob o lock do diário: a saída do app (que liga `halted` com ele) não cruza um encerramento.
        let journal = lock(&self.journal);
        let result = match target.keys.split_first() {
            _ if self.halted.load(Ordering::SeqCst) => Err(None),
            Some((root, others)) => terminate_members(self.control.as_ref(), *root, others).map_err(Some),
            None => Err(None),
        };
        drop(journal);
        match result {
            Ok(()) => {
                self.kills += 1;
                self.cooldown_until_ms = Some(now + COOLDOWN_MS);
                self.refusal = None;
                self.refused = None;
                self.skipped = None;
                self.trees.retain(|tree| tree.id != target.tree.id || target.process.is_some());
                self.last_kill = Some(KillView {
                    kind,
                    target: target.clone(),
                    at_ms: now,
                    decided_by,
                    memory_before_pct: self.reading.memory_pct,
                    memory_after_pct: None,
                    cpu_before_pct: self.reading.cpu_pct,
                });
                events.push(EmergencyEvent::Killed { kind, target, decided_by, threshold_pct: self.threshold(kind), before: self.reading });
                if self.kills >= MAX_KILLS_PER_EPISODE {
                    events.push(EmergencyEvent::LimitReached { kills: self.kills });
                }
            }
            Err(None) => {
                let reason = t(if target.keys.is_empty() { "emergency_be.check.target_ended" } else { "emergency_be.skipped.app_closing" });
                self.skipped = Some(SkippedView { at_ms: now, target: target.tree.clone(), reason: reason.clone() });
                events.push(EmergencyEvent::Skipped { kind, target, decided_by, reason });
            }
            Err(Some(err)) if err.is_target_lost() => {
                self.skipped = Some(SkippedView { at_ms: now, target: target.tree.clone(), reason: err.reason.clone() });
                events.push(EmergencyEvent::Skipped { kind, target, decided_by, reason: err.reason });
            }
            Err(Some(err)) => {
                // Uma recusa não troca de alvo: a próxima tentativa (no máximo uma) é no mesmo.
                let attempts = match self.refusal.take() {
                    Some((id, attempts)) if id == target.tree.id => attempts + 1,
                    _ => 1,
                };
                self.refusal = Some((target.tree.id.clone(), attempts));
                self.refused = Some(SkippedView { at_ms: now, target: target.tree.clone(), reason: err.reason.clone() });
                events.push(EmergencyEvent::Refused { kind, target, reason: err.reason, attempt: attempts });
            }
        }
    }

    /// Emergência de CPU: teto de 50% na árvore de trabalho com mais CPU, gravado no diário antes;
    /// sai quando a CPU volta ao normal (60 s fora da saturação) ou a árvore termina.
    fn follow_cap(&mut self, classification: &Classification, now: u64, events: &mut Vec<EmergencyEvent>) {
        if let Some(cap) = &self.cap {
            let alive = self.trees.iter().any(|tree| tree.id == cap.tree.id);
            if !alive {
                self.release_cap(None, events);
            } else if classification.cpu == CpuState::Normal {
                self.release_cap(Some(Decider::Rule), events);
            }
            return;
        }
        if classification.cpu != CpuState::Emergency || self.cap_blocked || self.halted.load(Ordering::SeqCst) {
            return;
        }
        let Some(tree) = self.trees.iter().filter(|t| t.kind == TreeKind::Work).max_by(|a, b| a.cpu_pct.total_cmp(&b.cpu_pct)).cloned() else {
            return;
        };
        let root = ProcessKey { pid: tree.root_pid, started_at_s: tree.root_started_at_s };
        let job_name = cpu_cap::job_name(root);
        let members: Vec<ProcessKey> = tree.members.iter().map(|m| m.key).collect();
        let mut journal = lock(&self.journal);
        let entry = CapEntry { key: root, tree_id: tree.id.clone(), job_name: job_name.clone(), capped_at_ms: now };
        let result = journal
            .record_cap(entry)
            .map_err(|err| t_with("pressure_be.journal_failed_nothing_done", &[("err", &err)]))
            .and_then(|()| self.control.cap_cpu(root, &members, CPU_CAP_PCT).map_err(|err| err.reason));
        match result {
            Ok(_) => {
                drop(journal);
                let tree_ref = TreeRef::from(&tree);
                self.cap = Some(ActiveCap { tree: tree_ref.clone(), key: root, job_name, at_ms: now });
                events.push(EmergencyEvent::Capped { tree: tree_ref, threshold_pct: CPU_EMERGENCY_PCT });
            }
            Err(reason) => {
                let _ = journal.forget_cap(&root);
                drop(journal);
                self.cap_blocked = true;
                events.push(EmergencyEvent::CapRefused { tree: TreeRef::from(&tree), reason });
            }
        }
    }

    /// Zera o teto pelo nome e tira do diário. `decided_by` vazio: a árvore terminou (sem evento).
    fn release_cap(&mut self, decided_by: Option<Decider>, events: &mut Vec<EmergencyEvent>) {
        let Some(cap) = self.cap.take() else { return };
        let mut journal = lock(&self.journal);
        let _ = self.control.release_cap(&cap.job_name);
        let _ = journal.forget_cap(&cap.key);
        drop(journal);
        if let Some(decided_by) = decided_by {
            events.push(EmergencyEvent::Uncapped { tree: cap.tree, decided_by });
        }
    }

    /// "Cancelar": desarma, registra quem cancelou e arma de novo em 2 min (AC-PG-22).
    pub fn cancel(&mut self, now: u64) -> Result<Vec<EmergencyEvent>, String> {
        let countdown = self.countdown.take().ok_or_else(|| t("emergency_be.countdown_over"))?;
        let rearm_at_ms = now + REARM_AFTER_CANCEL_MS;
        self.cancelled = Some(CancelledView { at_ms: now, rearm_at_ms, target: countdown.target.tree.clone() });
        Ok(vec![EmergencyEvent::Cancelled { kind: countdown.kind, target: countdown.target, rearm_at_ms }])
    }

    /// "Encerrar agora": a mesma conferência, sem esperar os 15 s.
    pub fn kill_now(&mut self, now: u64) -> Result<Vec<EmergencyEvent>, String> {
        if self.countdown.is_none() {
            return Err(t("emergency_be.countdown_over"));
        }
        let mut events = Vec::new();
        self.execute(Decider::Owner, now, &mut events);
        Ok(events)
    }

    /// "Desfazer" do teto de CPU: o teto não volta sozinho neste episódio.
    pub fn uncap(&mut self, tree_id: &str) -> Result<Vec<EmergencyEvent>, String> {
        if self.cap.as_ref().is_none_or(|cap| cap.tree.id != tree_id) {
            return Err(t("emergency_be.cap_gone"));
        }
        let mut events = Vec::new();
        self.cap_blocked = true;
        self.release_cap(Some(Decider::Owner), &mut events);
        Ok(events)
    }

    pub fn view(&self) -> EmergencyView {
        EmergencyView {
            kind: self.kind,
            countdown: self.countdown.clone(),
            culprit: if self.countdown.is_some() { None } else { self.culprit.clone() },
            nothing_to_kill: self.kind == Some(EmergencyKind::Memory) && self.culprit.is_none() && self.countdown.is_none(),
            outside_top: self.outside_top.clone(),
            cancelled: self.cancelled.clone(),
            last_kill: self.last_kill.clone(),
            skipped: self.skipped.clone(),
            refused: self.refused.clone(),
            kills_in_episode: self.kills,
            limit_reached: self.kills >= MAX_KILLS_PER_EPISODE,
            cooldown_until_ms: self.cooldown_until_ms,
            cap: self.cap.as_ref().map(|cap| CapView { tree: cap.tree.clone(), at_ms: cap.at_ms }),
        }
    }
}
