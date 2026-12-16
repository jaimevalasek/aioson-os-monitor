//! Escada de alívio (Tema 3 do PRD): degrau 1 e freio preventivo aqui; degraus 2 e 3 em
//! [`super::relief`], chamados daqui a cada leitura e por comando do dono.
//!
//! - **Degrau 1:** no início de um episódio, a árvore de trabalho com mais memória (crítico) ou mais
//!   CPU (CPU saturada) recebe prioridade abaixo do normal e Efficiency mode (AC-PG-11). O freio sai
//!   quando o episódio termina (60 s fora da pressão). "Desfazer" tira o freio, e a escada não volta
//!   a frear sozinha naquele episódio; "Frear de novo" é do dono (AC-PG-12).
//! - **Freio preventivo:** compiladores e test runners do Play ficam abaixo do normal, sem Efficiency
//!   mode; desfeito o freio, voltam a esse nível (AC-PG-10, RULE-05).
//! - **"Nunca tocar":** o freio é permitido; pausar e encerrar nunca (RULE-01, AC-PG-15).
//! - **Recusa:** uma ação recusada pelo Windows ou pelo antivírus mostra o motivo e tem no máximo mais
//!   uma tentativa no episódio (AC-PG-19).
//!
//! Cada processo freado passa pelo diário antes da ação (RULE-07). Sem leitura boa dos processos ou
//! da memória, nada novo acontece (RULE-13).
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;

use super::classify::{Classification, MemoryState};
use super::config::PressureConfig;
use super::control::{ControlError, ControlErrorKind, Priority, ProcessControl, ProcessKey};
use super::journal::{self, ActionJournal, BrakeLevel, JournalEntry};
pub use super::relief::may_pause_or_kill;
use super::relief::{Hands, KillReport, PauseStepView, Relief, Request, ResumeCause, StaleStepView};
use super::trees::{StaleKind, TreeKind, TreeMember, WorkTree};
use crate::app_state::lock;
use crate::i18n::{t, t_with};

/// Uma ação recusada ganha no máximo mais uma tentativa no episódio.
pub const MAX_ATTEMPTS: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Decider {
    Rule,
    Owner,
    /// A IA conselheira escolheu e o app validou (RULE-04): "sugerido pela IA".
    Ai,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Metric {
    Memory,
    Cpu,
}

/// A árvore como o log e a notificação a nomeiam.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeRef {
    pub id: String,
    pub label: String,
    pub project: String,
}

impl From<&WorkTree> for TreeRef {
    fn from(tree: &WorkTree) -> Self {
        Self { id: tree.id.clone(), label: tree.label.clone(), project: tree.project.clone() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReleaseCause {
    /// "Desfazer" ou "Soltar freio".
    Undo,
    /// O episódio terminou (60 s fora da pressão).
    PressureGone,
}

/// O que aconteceu numa leitura ou num comando: vira linha de auditoria e, às vezes, notificação.
#[derive(Debug, Clone, PartialEq)]
pub enum LadderEvent {
    EpisodeStarted { at_ms: u64 },
    EpisodeEnded { rule_acted: bool, last_brake: Option<TreeRef> },
    Braked { tree: TreeRef, decided_by: Decider, metric: Option<Metric>, threshold_pct: Option<f64> },
    BrakeRefused { tree: TreeRef, decided_by: Decider, reason: String, attempt: u8 },
    Released { tree: TreeRef, decided_by: Decider, cause: ReleaseCause },
    Preventive { tree: TreeRef, on: bool },
    /// Degrau 2 ou "Pausar": a árvore fica congelada até o teto `until_ms`.
    Paused { tree: TreeRef, decided_by: Decider, other: Option<TreeRef>, until_ms: u64 },
    /// `reason`: a retomada falhou em algum processo (o motivo vai para o log).
    Resumed { tree: TreeRef, decided_by: Decider, cause: ResumeCause, reason: Option<String> },
    /// Degrau 3 ou "Encerrar"; `reason` é o motivo do degrau 3 ou "encerrado por você" e `stale`,
    /// o tipo da marca que as decisões leem (`None` no "Encerrar" de uma árvore sem marca).
    Killed { tree: TreeRef, decided_by: Decider, reason: String, stale: Option<StaleKind>, freed_bytes: u64 },
    KillRefused { tree: TreeRef, decided_by: Decider, reason: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BrakeStepStatus {
    Idle,
    Applied,
    /// "desfeito por você": o app não volta a frear sozinho neste episódio.
    Undone,
    /// O Windows ou o antivírus recusou, e as tentativas do episódio acabaram.
    Refused,
}

/// O degrau 1 como a escada o mostra.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrakeStepView {
    pub status: BrakeStepStatus,
    pub tree: Option<TreeRef>,
    /// Desde quando o freio está aplicado, ou quando o dono o tirou.
    pub at_ms: Option<u64>,
    pub decided_by: Option<Decider>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LadderView {
    pub brake: BrakeStepView,
    pub preventive_on: bool,
    pub pause: PauseStepView,
    pub stale: StaleStepView,
}

impl Default for LadderView {
    fn default() -> Self {
        Self {
            brake: BrakeStepView { status: BrakeStepStatus::Idle, tree: None, at_ms: None, decided_by: None, reason: None },
            preventive_on: true,
            pause: PauseStepView::default(),
            stale: StaleStepView::default(),
        }
    }
}

/// Uma leitura para a escada.
pub struct TickInput<'a> {
    pub now_ms: u64,
    /// `None` quando a leitura de memória e CPU falhou.
    pub classification: Option<Classification>,
    /// `false` quando a leitura dos processos falhou: as árvores não valem.
    pub processes_ok: bool,
    pub config: &'a PressureConfig,
    /// Modo ausente: os degraus 2 e 3 agem sem confirmação (AC-PG-36).
    pub away_mode: bool,
}

#[derive(Debug, Clone)]
struct Applied {
    tree: TreeRef,
    since_ms: u64,
    decided_by: Decider,
    /// O que disparou o degrau 1 (vazio no freio do dono).
    metric: Option<Metric>,
    threshold_pct: Option<f64>,
}

#[derive(Debug, Clone)]
struct Refusal {
    tree: TreeRef,
    attempts: u8,
    reason: String,
}

/// O estado da escada entre leituras.
pub struct Ladder {
    control: Box<dyn ProcessControl>,
    journal: Arc<Mutex<ActionJournal>>,
    /// Ligado na saída do app: nenhuma ação nova depois de desfazer tudo.
    halted: Arc<AtomicBool>,
    episode: Option<u64>,
    rule_acted: bool,
    /// Quando o degrau 1 agiu sozinho neste episódio: a IA conselheira espera 30 s depois disso.
    step1_at_ms: Option<u64>,
    last_brake: Option<TreeRef>,
    auto: Option<Applied>,
    early: Option<Applied>,
    early_undo: Option<String>,
    undone: Option<(TreeRef, u64)>,
    manual: BTreeMap<String, Applied>,
    refusals: HashMap<String, Refusal>,
    /// Processos que recusaram o freio preventivo: não são tentados de novo.
    refused_keys: HashSet<ProcessKey>,
    preventive_trees: HashSet<String>,
    preventive_on: bool,
    trees: Vec<WorkTree>,
    /// A última leitura dos processos foi boa: sem ela, nenhum comando age (RULE-13).
    trees_fresh: bool,
    /// Degraus 2 e 3.
    relief: Relief,
    classification: Option<Classification>,
    config: PressureConfig,
}

fn not_found() -> String {
    t("pressure_be.tree_gone")
}

impl Ladder {
    pub fn new(control: Box<dyn ProcessControl>, journal: Arc<Mutex<ActionJournal>>, halted: Arc<AtomicBool>) -> Self {
        Self {
            control,
            journal,
            halted,
            episode: None,
            rule_acted: false,
            step1_at_ms: None,
            last_brake: None,
            auto: None,
            early: None,
            early_undo: None,
            undone: None,
            manual: BTreeMap::new(),
            refusals: HashMap::new(),
            refused_keys: HashSet::new(),
            preventive_trees: HashSet::new(),
            preventive_on: true,
            trees: Vec::new(),
            trees_fresh: false,
            relief: Relief::default(),
            classification: None,
            config: PressureConfig::default(),
        }
    }

    fn request(&self, now_ms: u64) -> Request<'_> {
        Request { now_ms, trees: &self.trees, classification: self.classification, config: &self.config }
    }

    /// Escada esgotada (Definições): cada degrau que age sozinho no modo atual já agiu ou não tem
    /// alvo. Com o dono presente, só o freio age sozinho; uma proposta esperando o dono não conta.
    pub fn is_exhausted(&self, away_mode: bool) -> bool {
        let has_target = self
            .trees
            .iter()
            .any(|tree| tree.kind == TreeKind::Work && self.refusals.get(&tree.id).is_none_or(|r| r.attempts < MAX_ATTEMPTS));
        let brake_done = self.rule_acted || self.undone.is_some() || !has_target;
        brake_done && (!away_mode || self.relief.is_exhausted(&self.request(0)))
    }

    /// O freio do degrau 1 ou do dono está aplicado em alguma árvore (condição da emergência de CPU).
    pub fn has_brake(&self) -> bool {
        self.auto.is_some() || !self.manual.is_empty()
    }

    pub fn early_undo(&self) -> Option<&str> {
        self.early_undo.as_deref()
    }

    pub fn early_target(&self) -> Option<&TreeRef> {
        self.early.as_ref().map(|a| &a.tree)
    }

    pub fn can_anticipate(&self, tree: &WorkTree, config: &PressureConfig) -> bool {
        config.extra_enabled() && self.early_undo.is_none() && self.undone.is_none()
            && self.auto.is_none() && !self.manual.contains_key(&tree.id)
            && self.relief.paused_until(&tree.id).is_none()
            && super::cooperative::eligible(tree, config)
    }

    pub fn prepare_early(&mut self, target: Option<&WorkTree>, input: &TickInput<'_>, reset: bool) {
        if reset { self.early_undo = None; }
        self.early = target.filter(|tree| self.can_anticipate(tree, input.config)).map(|tree| Applied {
            tree: TreeRef::from(tree), since_ms: input.now_ms, decided_by: Decider::Rule,
            metric: Some(Metric::Memory), threshold_pct: Some(input.config.attention_pct.into()),
        });
    }

    pub fn tick(&mut self, input: &TickInput<'_>, trees: &mut [WorkTree]) -> Vec<LadderEvent> {
        let mut events = Vec::new();
        self.preventive_on = input.config.preventive_brake;
        self.config = input.config.clone();
        self.classification = input.classification;
        if let Some(classification) = input.classification {
            self.follow_episode(classification.episode_started_at_ms, input.now_ms, &mut events);
        }
        self.trees_fresh = input.processes_ok && input.classification.is_some();
        let fresh_trees = input.processes_ok.then_some(&*trees);
        let hands = Hands { control: self.control.as_ref(), journal: &self.journal, halted: &self.halted };
        events.extend(self.relief.follow(&hands, input.now_ms, input.classification, fresh_trees));
        if input.processes_ok {
            self.trees = trees.to_vec();
            self.forget_ended_trees();
            let pressured = input.classification.is_some_and(|c| c.is_pressured());
            if pressured && self.auto.is_none() && self.undone.is_none() {
                self.pick_auto_target(input, trees);
            }
            // On escalation the normal ladder owns the brake. Reconcile just once.
            if pressured || !input.config.extra_enabled() || !self.trees_fresh || self.early.as_ref().is_some_and(|a| {
                !trees.iter().any(|t| t.id == a.tree.id && super::cooperative::eligible(t, input.config)
                    && self.relief.paused_until(&t.id).is_none())
            }) {
                self.early = None;
            }
            self.reconcile(input.now_ms, input.config, &mut events);
            if input.away_mode && input.classification.is_some() && !self.halted.load(Ordering::SeqCst) {
                let hands = Hands { control: self.control.as_ref(), journal: &self.journal, halted: &self.halted };
                let request = Request { now_ms: input.now_ms, trees: &self.trees, classification: self.classification, config: &self.config };
                events.extend(self.relief.act_away(&hands, &request));
            }
        }
        self.mark(trees, input.config);
        events
    }

    fn follow_episode(&mut self, episode: Option<u64>, now_ms: u64, events: &mut Vec<LadderEvent>) {
        if episode == self.episode {
            return;
        }
        if self.episode.is_some() {
            if let Some(auto) = self.auto.take() {
                events.push(LadderEvent::Released { tree: auto.tree, decided_by: Decider::Rule, cause: ReleaseCause::PressureGone });
            }
            // O freio sugerido pela IA vale para o episódio, como o do degrau 1.
            let ai_brakes: Vec<String> = self.manual.iter().filter(|(_, a)| a.decided_by == Decider::Ai).map(|(id, _)| id.clone()).collect();
            for id in ai_brakes {
                if let Some(applied) = self.manual.remove(&id) {
                    events.push(LadderEvent::Released { tree: applied.tree, decided_by: Decider::Rule, cause: ReleaseCause::PressureGone });
                }
            }
            events.push(LadderEvent::EpisodeEnded { rule_acted: self.rule_acted, last_brake: self.last_brake.take() });
        }
        self.auto = None;
        self.undone = None;
        self.refusals.clear();
        self.relief.new_episode();
        self.rule_acted = false;
        self.step1_at_ms = None;
        self.episode = episode;
        if episode.is_some() {
            events.push(LadderEvent::EpisodeStarted { at_ms: now_ms });
        }
    }

    fn forget_ended_trees(&mut self) {
        let alive: HashSet<&str> = self.trees.iter().map(|tree| tree.id.as_str()).collect();
        if self.auto.as_ref().is_some_and(|auto| !alive.contains(auto.tree.id.as_str())) {
            self.auto = None;
        }
        self.manual.retain(|id, _| alive.contains(id.as_str()));
        self.preventive_trees.retain(|id| alive.contains(id.as_str()));
    }

    /// Crítico: a árvore de trabalho com mais memória; CPU saturada: a de mais CPU. Uma árvore cujas
    /// tentativas acabaram no episódio fica de fora.
    fn pick_auto_target(&mut self, input: &TickInput<'_>, trees: &[WorkTree]) {
        let Some(classification) = input.classification else { return };
        let by_memory = matches!(classification.memory, MemoryState::Critical | MemoryState::Emergency);
        let candidates = trees.iter().filter(|tree| {
            tree.kind == TreeKind::Work && self.early_undo.as_ref() != Some(&tree.id)
                && self.refusals.get(&tree.id).is_none_or(|r| r.attempts < MAX_ATTEMPTS)
        });
        let target = if by_memory {
            candidates.max_by_key(|tree| tree.memory_bytes)
        } else {
            candidates.max_by(|a, b| a.cpu_pct.total_cmp(&b.cpu_pct))
        };
        let t = input.config;
        let (metric, threshold) = if by_memory {
            (Metric::Memory, f64::from(t.critical_pct))
        } else {
            (Metric::Cpu, f64::from(t.cpu_saturated_pct))
        };
        if let Some(tree) = target {
            self.auto = Some(Applied {
                tree: TreeRef::from(tree),
                since_ms: input.now_ms,
                decided_by: Decider::Rule,
                metric: Some(metric),
                threshold_pct: Some(threshold),
            });
        }
    }

    /// O nível que cada processo das árvores deve ter agora.
    fn desired(&self, config: &PressureConfig) -> HashMap<ProcessKey, (BrakeLevel, usize)> {
        let mut desired = HashMap::new();
        for (index, tree) in self.trees.iter().enumerate() {
            let braked = self.auto.as_ref().is_some_and(|a| a.tree.id == tree.id)
                || self.early_target().is_some_and(|t| t.id == tree.id) || self.manual.contains_key(&tree.id);
            let level = if braked {
                Some(BrakeLevel::Brake)
            } else if config.preventive_brake && tree.kind == TreeKind::Work && tree.is_build_or_test {
                Some(BrakeLevel::Preventive)
            } else {
                None
            };
            if let Some(level) = level {
                for member in &tree.members {
                    desired.insert(member.key, (level, index));
                }
            }
        }
        desired
    }

    /// Leva cada processo ao nível desejado, passando pelo diário antes de agir.
    fn reconcile(&mut self, now_ms: u64, config: &PressureConfig, events: &mut Vec<LadderEvent>) {
        let journal_arc = Arc::clone(&self.journal);
        let mut journal = lock(&journal_arc);
        if self.halted.load(Ordering::SeqCst) {
            return;
        }
        let desired = self.desired(config);
        // Primeiro o que sai: processos sem freio desejado (ou que terminaram).
        let stale: Vec<JournalEntry> = journal.entries().filter(|e| !desired.contains_key(&e.key)).copied().collect();
        for entry in stale {
            let _ = journal::undo(self.control.as_ref(), &entry);
            let _ = journal.forget(&entry.key);
        }
        let in_journal: HashSet<u32> = journal.entries().map(|e| e.key.pid).collect();
        let mut root_failures: Vec<(usize, ControlError)> = Vec::new();
        let mut preventive_now: HashSet<usize> = HashSet::new();
        for (key, (level, index)) in &desired {
            let tree = &self.trees[*index];
            let Some(member) = tree.members.iter().find(|m| m.key == *key) else { continue };
            if *level == BrakeLevel::Preventive && self.refused_keys.contains(key) {
                continue;
            }
            let parent_braked = member.parent_pid.is_some_and(|pid| in_journal.contains(&pid));
            match self.apply(&mut journal, member, *level, parent_braked, now_ms) {
                Ok(()) => {
                    if *level == BrakeLevel::Preventive {
                        preventive_now.insert(*index);
                    }
                }
                Err(err) if err.is_target_lost() && !self.early_target().is_some_and(|t| t.id == tree.id) => {}
                Err(err) => {
                    if *level == BrakeLevel::Preventive {
                        self.refused_keys.insert(*key);
                    } else if member.key.pid == tree.root_pid {
                        root_failures.push((*index, err));
                    }
                }
            }
        }
        drop(journal);
        self.note_preventive(&preventive_now, config, events);
        self.note_auto(root_failures, events);
    }

    fn apply(&self, journal: &mut ActionJournal, member: &TreeMember, level: BrakeLevel, parent_braked: bool, now_ms: u64) -> Result<(), ControlError> {
        let key = member.key;
        let current = journal.get(&key).copied();
        match current.map(|entry| entry.level) {
            Some(existing) if existing == level => Ok(()),
            Some(_) => {
                let entry = JournalEntry { level, at_ms: now_ms, ..current.expect("entry exists") };
                journal.record(entry).map_err(journal_error)?;
                self.control.set_efficiency(key, level == BrakeLevel::Brake)
            }
            None => {
                let priority = self.control.priority(key)?;
                // Um filho criado por um processo freado já nasce abaixo do normal: o original é o normal.
                let original = if priority.is_below_normal() && parent_braked { Priority::Normal } else { priority };
                journal.record(JournalEntry { key, original, level, at_ms: now_ms }).map_err(journal_error)?;
                let result = self.control.set_priority(key, Priority::BelowNormal).and_then(|()| {
                    if level == BrakeLevel::Brake { self.control.set_efficiency(key, true) } else { Ok(()) }
                });
                if result.is_err() {
                    let entry = JournalEntry { key, original, level, at_ms: now_ms };
                    let _ = journal::undo(self.control.as_ref(), &entry);
                    let _ = journal.forget(&key);
                }
                result
            }
        }
    }

    fn note_preventive(&mut self, now: &HashSet<usize>, config: &PressureConfig, events: &mut Vec<LadderEvent>) {
        for index in now {
            let tree = &self.trees[*index];
            if self.preventive_trees.insert(tree.id.clone()) {
                events.push(LadderEvent::Preventive { tree: TreeRef::from(tree), on: true });
            }
        }
        if !config.preventive_brake && !self.preventive_trees.is_empty() {
            for id in std::mem::take(&mut self.preventive_trees) {
                if let Some(tree) = self.trees.iter().find(|tree| tree.id == id) {
                    events.push(LadderEvent::Preventive { tree: TreeRef::from(tree), on: false });
                }
            }
        }
    }

    /// O freio automático aplicado vira evento; recusado, conta a tentativa e solta o alvo para a
    /// próxima leitura tentar de novo (no máximo uma vez).
    fn note_auto(&mut self, root_failures: Vec<(usize, ControlError)>, events: &mut Vec<LadderEvent>) {
        let mut refused_auto = false;
        for (index, err) in root_failures {
            let tree = TreeRef::from(&self.trees[index]);
            if self.auto.as_ref().is_some_and(|auto| auto.tree.id == tree.id) {
                let refusal = self.refusals.entry(tree.id.clone()).or_insert(Refusal { tree: tree.clone(), attempts: 0, reason: String::new() });
                refusal.attempts += 1;
                refusal.reason = err.reason.clone();
                events.push(LadderEvent::BrakeRefused { tree, decided_by: Decider::Rule, reason: err.reason, attempt: refusal.attempts });
                self.auto = None;
                refused_auto = true;
            } else if self.early_target().is_some_and(|t| t.id == tree.id) {
                self.early = None;
                events.push(LadderEvent::BrakeRefused { tree, decided_by: Decider::Rule, reason: err.reason, attempt: 1 });
            } else if self.manual.remove(&tree.id).is_some() {
                events.push(LadderEvent::BrakeRefused { tree, decided_by: Decider::Owner, reason: err.reason, attempt: 1 });
            }
        }
        if refused_auto {
            return;
        }
        if let Some(auto) = self.auto.as_ref()
            && self.last_brake.as_ref() != Some(&auto.tree)
        {
            self.rule_acted = true;
            self.step1_at_ms.get_or_insert(auto.since_ms);
            self.last_brake = Some(auto.tree.clone());
            events.push(LadderEvent::Braked {
                tree: auto.tree.clone(),
                decided_by: Decider::Rule,
                metric: auto.metric,
                threshold_pct: auto.threshold_pct,
            });
        }
    }

    /// Marca nas árvores o freio aplicado, a pausa e o "nunca tocar" do dono.
    fn mark(&self, trees: &mut [WorkTree], config: &PressureConfig) {
        let journal = lock(&self.journal);
        for tree in trees.iter_mut() {
            let levels = tree.members.iter().filter_map(|m| journal.get(&m.key)).map(|e| e.level);
            tree.brake = levels.max_by_key(|level| matches!(level, BrakeLevel::Brake));
            tree.paused_until_ms = self.relief.paused_until(&tree.id);
            tree.never_touch = tree
                .members
                .iter()
                .find(|m| m.key.pid == tree.root_pid)
                .and_then(|root| config.never_touch_for(&root.name, root.exe.as_deref(), root.cwd.as_deref()))
                .map(|item| item.label());
        }
    }

    /// "Frear" e "Frear de novo": freio do dono numa árvore, aplicado agora.
    pub fn brake(&mut self, tree_id: &str, now_ms: u64, config: &PressureConfig) -> Result<Vec<LadderEvent>, String> {
        self.brake_as(tree_id, now_ms, config, Decider::Owner)
    }

    /// O freio do dono ou da IA conselheira; o da IA sai sozinho no fim do episódio.
    pub fn brake_as(&mut self, tree_id: &str, now_ms: u64, config: &PressureConfig, decided_by: Decider) -> Result<Vec<LadderEvent>, String> {
        self.check_fresh()?;
        let tree = self.trees.iter().find(|tree| tree.id == tree_id).ok_or_else(not_found)?;
        let tree_ref = TreeRef::from(tree);
        let applied = Applied { tree: tree_ref.clone(), since_ms: now_ms, decided_by, metric: None, threshold_pct: None };
        self.manual.insert(tree_id.to_string(), applied);
        let mut events = Vec::new();
        self.reconcile(now_ms, config, &mut events);
        if let Some(LadderEvent::BrakeRefused { reason, .. }) = events.iter().find(|e| matches!(e, LadderEvent::BrakeRefused { .. })) {
            return Err(t_with("ladder_be.brake_failed", &[("label", &tree_ref.label), ("reason", &reason)]));
        }
        events.push(LadderEvent::Braked { tree: tree_ref, decided_by, metric: None, threshold_pct: None });
        Ok(events)
    }

    /// "Desfazer" e "Soltar freio": tira o freio da árvore. No episódio, a escada não volta a
    /// frear sozinha (AC-PG-12).
    pub fn release(&mut self, tree_id: &str, now_ms: u64, config: &PressureConfig) -> Result<Vec<LadderEvent>, String> {
        self.check_fresh()?;
        let auto = self.auto.take_if(|auto| auto.tree.id == tree_id);
        let manual = self.manual.remove(tree_id);
        let early = self.early.take_if(|a| a.tree.id == tree_id);
        if early.is_some() {
            self.early_undo = Some(tree_id.to_owned());
        }
        let Some(applied) = auto.clone().or(manual).or(early) else {
            return Err(t("ladder_be.brake_gone"));
        };
        if auto.is_some() || self.episode.is_some() {
            self.undone = Some((applied.tree.clone(), now_ms));
        }
        let mut events = Vec::new();
        self.reconcile(now_ms, config, &mut events);
        events.push(LadderEvent::Released { tree: applied.tree, decided_by: Decider::Owner, cause: ReleaseCause::Undo });
        Ok(events)
    }

    /// "Pausar" (degrau 2 ou detalhe): congela a árvore até o teto, depois da confirmação do dono.
    pub fn pause(&mut self, tree_id: &str, now_ms: u64) -> Result<Vec<LadderEvent>, String> {
        self.pause_as(tree_id, now_ms, Decider::Owner)
    }

    /// A pausa do dono ou, no modo ausente, a da IA conselheira validada.
    pub fn pause_as(&mut self, tree_id: &str, now_ms: u64, decided_by: Decider) -> Result<Vec<LadderEvent>, String> {
        self.check_fresh()?;
        let hands = Hands { control: self.control.as_ref(), journal: &self.journal, halted: &self.halted };
        let request = Request { now_ms, trees: &self.trees, classification: self.classification, config: &self.config };
        self.relief.pause(&hands, &request, tree_id, decided_by)
    }

    /// "Retomar agora" e "Retomar": vale mesmo sem leitura boa, porque só solta.
    pub fn resume(&mut self, tree_id: &str, now_ms: u64) -> Result<Vec<LadderEvent>, String> {
        let hands = Hands { control: self.control.as_ref(), journal: &self.journal, halted: &self.halted };
        self.relief.resume(&hands, tree_id, now_ms)
    }

    /// "Encerrar" do detalhe e "Encerrar os N" do degrau 3, depois da confirmação do dono.
    pub fn kill(&mut self, tree_ids: &[String], from_ladder: bool, now_ms: u64) -> Result<(KillReport, Vec<LadderEvent>), String> {
        self.check_fresh()?;
        let hands = Hands { control: self.control.as_ref(), journal: &self.journal, halted: &self.halted };
        let request = Request { now_ms, trees: &self.trees, classification: self.classification, config: &self.config };
        self.relief.kill(&hands, &request, tree_ids, from_ladder)
    }

    /// Degrau 3 escolhido pela IA conselheira no modo ausente: as mesmas conferências do degrau 3.
    pub fn kill_stale_as_ai(&mut self, tree_ids: &[String], now_ms: u64) -> Result<(KillReport, Vec<LadderEvent>), String> {
        self.check_fresh()?;
        let hands = Hands { control: self.control.as_ref(), journal: &self.journal, halted: &self.halted };
        let request = Request { now_ms, trees: &self.trees, classification: self.classification, config: &self.config };
        self.relief.kill_as(&hands, &request, tree_ids, true, Decider::Ai)
    }

    /// Quando o degrau 1 agiu sozinho no episódio de agora.
    pub fn step1_at_ms(&self) -> Option<u64> {
        self.step1_at_ms
    }

    fn check_fresh(&self) -> Result<(), String> {
        if self.trees_fresh {
            Ok(())
        } else {
            Err(t("ladder_be.no_reading"))
        }
    }

    /// A árvore freada pelo degrau 1 agora ("Desfazer" da notificação).
    pub fn auto_target(&self) -> Option<&TreeRef> {
        self.auto.as_ref().or(self.early.as_ref()).map(|auto| &auto.tree)
    }

    /// As marcas de uma árvore depois de um comando, sem esperar a próxima leitura.
    pub fn refresh_marks(&self, trees: &mut [WorkTree], config: &PressureConfig) {
        self.mark(trees, config);
    }

    pub fn view(&self) -> LadderView {
        let applied = self.auto.as_ref().or(self.early.as_ref()).or_else(|| self.manual.values().next());
        let brake = if let Some(applied) = applied {
            BrakeStepView {
                status: BrakeStepStatus::Applied,
                tree: Some(applied.tree.clone()),
                at_ms: Some(applied.since_ms),
                decided_by: Some(applied.decided_by),
                reason: None,
            }
        } else if let Some((tree, at_ms)) = self.undone.as_ref().filter(|_| self.episode.is_some()) {
            BrakeStepView { status: BrakeStepStatus::Undone, tree: Some(tree.clone()), at_ms: Some(*at_ms), decided_by: Some(Decider::Owner), reason: None }
        } else if let Some(refusal) = self.refusals.values().find(|r| r.attempts >= MAX_ATTEMPTS) {
            BrakeStepView {
                status: BrakeStepStatus::Refused,
                tree: Some(refusal.tree.clone()),
                at_ms: None,
                decided_by: Some(Decider::Rule),
                reason: Some(refusal.reason.clone()),
            }
        } else {
            LadderView::default().brake
        };
        let request = self.request(0);
        LadderView {
            brake,
            preventive_on: self.preventive_on,
            pause: self.relief.pause_view(&request),
            stale: self.relief.stale_view(&request),
        }
    }
}

fn journal_error(err: std::io::Error) -> ControlError {
    ControlError::new(ControlErrorKind::Failed, t_with("pressure_be.journal_failed_nothing_done", &[("err", &err)]))
}
