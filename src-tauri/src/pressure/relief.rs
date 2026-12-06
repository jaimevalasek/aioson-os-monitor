//! Degraus 2 e 3 da escada (Tema 3 do PRD) e as ações "Pausar", "Retomar" e "Encerrar" do detalhe.
//!
//! - **Degrau 2 (pausa):** com memória crítica ou CPU saturada e 2 ou mais trabalhos pesados, a
//!   escada propõe pausar o mais novo; com o dono presente, só pausa depois da confirmação
//!   (AC-PG-13). A pausa retoma com o fim do outro, a memória abaixo da atenção, "Retomar agora" ou o
//!   teto, e a árvore não é proposta de novo no episódio (RULE-05, RULE-07).
//! - **Degrau 3 (órfãos, esquecidos e duplicados):** só sob pressão, a escada mostra os candidatos;
//!   encerrar pede confirmação e confere de novo, na hora, que cada um continua candidato (AC-PG-14,
//!   RULE-13).
//! - **Modo ausente** ([`Relief::act_away`], AC-PG-36): os degraus 2 (salvo o BR-01) e 3 agem sem
//!   confirmação, pelos mesmos caminhos e conferências, com no máximo duas tentativas por alvo no
//!   episódio (BR-02).
//! - **"Nunca tocar", Play, bancos e CLIs de agente** nunca são pausados nem encerrados, por nenhum
//!   caminho ([`may_pause_or_kill`], RULE-01, RULE-02).
//!
//! Cada processo pausado passa pelo diário antes de ser suspenso (RULE-07); o encerramento confere o
//! horário de criação de cada processo antes de agir (RULE-13).
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

use super::classify::{Classification, MemoryState};
use super::config::PressureConfig;
use super::control::{ControlError, ProcessControl, ProcessKey};
use super::journal::{self, ActionJournal, PauseEntry};
use super::ladder::{Decider, LadderEvent, TreeRef};
use super::trees::{StaleMark, TreeKind, WorkTree};
use crate::app_state::lock;

/// Spike de 2026-12-04 (`researchs/resource-pressure-spike-2026/summary.md`): um `cargo build`
/// suspenso por 3 min sob uma sessão real do Claude Code e outra do Codex voltou e terminou sem o
/// agente abortar. No modo ausente (Fase 5), o degrau 2 pode pausar sem confirmação; com `false`, ele
/// pediria confirmação nos dois modos (BR-01, AC-PG-36).
pub const AUTO_PAUSE_WHEN_AWAY: bool = true;

/// O degrau 2 pede confirmação? Com o dono presente, sempre; no modo ausente, só pelo BR-01.
pub fn pause_needs_confirmation(away_mode: bool) -> bool {
    !(away_mode && AUTO_PAUSE_WHEN_AWAY)
}

/// Por que uma pausa terminou.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ResumeCause {
    /// O outro trabalho pesado terminou.
    OtherFinished,
    /// A memória caiu abaixo da atenção.
    MemoryCalm,
    /// "Retomar agora" ou "Retomar".
    Owner,
    /// A pausa chegou ao teto (pausa máxima das configurações).
    Ceiling,
}

#[derive(Debug, Clone, PartialEq)]
struct ActivePause {
    tree: TreeRef,
    other: Option<TreeRef>,
    since_ms: u64,
    until_ms: u64,
    decided_by: Decider,
    /// A memória estava na atenção ou acima ao pausar: cair abaixo dela retoma.
    resume_on_memory: bool,
    keys: Vec<ProcessKey>,
}

/// A pausa de agora, como a escada e o detalhe a mostram.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PausedView {
    pub tree: TreeRef,
    pub other: Option<TreeRef>,
    pub at_ms: u64,
    pub until_ms: u64,
    pub decided_by: Decider,
    pub resume_on_memory: bool,
}

/// O que o degrau 2 propõe: pausar o trabalho pesado mais novo para o outro terminar.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PauseProposal {
    pub tree: TreeRef,
    pub other: Option<TreeRef>,
    pub growth_mb_per_min: f64,
    pub resume_on_memory: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumedView {
    pub tree: TreeRef,
    pub at_ms: u64,
    pub cause: ResumeCause,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PauseStepView {
    pub paused: Option<PausedView>,
    pub proposal: Option<PauseProposal>,
    /// A última pausa do episódio que já foi retomada.
    pub resumed: Option<ResumedView>,
    /// A pausa máxima das configurações (o teto), em minutos.
    pub max_mins: u32,
}

/// Um candidato do degrau 3 com o motivo.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaleCandidate {
    pub tree: TreeRef,
    pub mark: StaleMark,
    pub memory_bytes: u64,
    pub process_count: usize,
}

/// O que um encerramento devolveu.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KillDone {
    pub at_ms: u64,
    pub trees: Vec<TreeRef>,
    pub freed_bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaleStepView {
    pub candidates: Vec<StaleCandidate>,
    /// O degrau 3 já encerrou neste episódio.
    pub done: Option<KillDone>,
}

/// Uma árvore que não foi encerrada, com o motivo.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KillRefusal {
    pub tree: TreeRef,
    pub reason: String,
}

/// Resposta de `kill_trees`: o que saiu, a memória devolvida e o que ficou.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KillReport {
    pub killed: Vec<TreeRef>,
    pub freed_bytes: u64,
    pub refused: Vec<KillRefusal>,
}

/// O que a escada precisa para agir sobre processos.
pub struct Hands<'a> {
    pub control: &'a dyn ProcessControl,
    pub journal: &'a Mutex<ActionJournal>,
    /// Ligado na saída do app: nada novo depois de retomar tudo.
    pub halted: &'a AtomicBool,
}

/// Uma ação pedida sobre as árvores da última leitura.
pub struct Request<'a> {
    pub now_ms: u64,
    pub trees: &'a [WorkTree],
    pub classification: Option<Classification>,
    pub config: &'a PressureConfig,
}

impl Request<'_> {
    fn is_pressured(&self) -> bool {
        self.classification.is_some_and(|c| c.is_pressured())
    }

    fn find(&self, tree_id: &str) -> Option<&WorkTree> {
        self.trees.iter().find(|tree| tree.id == tree_id)
    }
}

/// Estado dos degraus 2 e 3 entre leituras.
#[derive(Debug, Default)]
pub struct Relief {
    pauses: BTreeMap<String, ActivePause>,
    paused_in_episode: HashSet<String>,
    resumed: Option<ResumedView>,
    last_kill: Option<KillDone>,
    /// Tentativas do modo ausente no episódio, por degrau e árvore (no máximo duas, BR-02).
    away_attempts: HashMap<(u8, String), u8>,
}

/// No modo ausente, um alvo recusado tem no máximo mais uma tentativa no episódio.
const AWAY_MAX_ATTEMPTS: u8 = 2;

fn heavy_work(trees: &[WorkTree]) -> impl Iterator<Item = &WorkTree> {
    trees.iter().filter(|tree| tree.kind == TreeKind::Work && tree.is_heavy)
}

/// O outro trabalho pesado: o mais antigo, que deve terminar primeiro.
fn other_heavy<'a>(trees: &'a [WorkTree], except: &str) -> Option<&'a WorkTree> {
    heavy_work(trees).filter(|tree| tree.id != except).min_by_key(|tree| (tree.root_started_at_s, tree.root_pid))
}

fn memory_at_attention(classification: Option<Classification>) -> bool {
    classification.is_some_and(|c| c.memory != MemoryState::Normal)
}

impl Relief {
    /// Episódio novo: a escada pode propor de novo e o "feito" do degrau 3 some.
    pub fn new_episode(&mut self) {
        self.paused_in_episode.clear();
        self.resumed = None;
        self.last_kill = None;
        self.away_attempts.clear();
    }

    fn away_open(&self, step: u8, tree_id: &str) -> bool {
        self.away_attempts.get(&(step, tree_id.to_string())).is_none_or(|n| *n < AWAY_MAX_ATTEMPTS)
    }

    fn away_try(&mut self, step: u8, tree_id: &str) {
        *self.away_attempts.entry((step, tree_id.to_string())).or_insert(0) += 1;
    }

    /// Modo ausente, a cada leitura boa sob pressão (AC-PG-36): o degrau 2 pausa a proposta sem
    /// confirmação, salvo o BR-01, e o degrau 3 encerra os candidatos. "Nunca tocar", Play, bancos e
    /// CLIs ficam de fora pelos mesmos filtros do dono (RULE-01, RULE-05).
    pub fn act_away(&mut self, hands: &Hands<'_>, request: &Request<'_>) -> Vec<LadderEvent> {
        let mut events = Vec::new();
        if !request.is_pressured() {
            return events;
        }
        if !pause_needs_confirmation(true)
            && let Some(proposal) = self.proposal(request).filter(|p| self.away_open(2, &p.tree.id))
        {
            self.away_try(2, &proposal.tree.id);
            if let Ok(paused) = self.pause(hands, request, &proposal.tree.id, Decider::Rule) {
                events.extend(paused);
            }
        }
        let ids: Vec<String> = Self::candidates(request).into_iter().map(|c| c.tree.id).filter(|id| self.away_open(3, id)).collect();
        for id in &ids {
            self.away_try(3, id);
        }
        if !ids.is_empty() {
            let (report, killed) = self.kill_checked(hands, request, &ids, true, Decider::Rule);
            if !report.killed.is_empty() {
                self.last_kill = Some(KillDone { at_ms: request.now_ms, trees: report.killed.clone(), freed_bytes: report.freed_bytes });
            }
            events.extend(killed);
        }
        events
    }

    pub fn paused_until(&self, tree_id: &str) -> Option<u64> {
        self.pauses.get(tree_id).map(|pause| pause.until_ms)
    }

    /// O degrau 2 propõe pausar o pesado mais novo, sob pressão, com 2 ou mais pesados e sem outra
    /// pausa aplicada. Uma árvore já pausada no episódio não volta a ser proposta.
    fn proposal(&self, request: &Request<'_>) -> Option<PauseProposal> {
        if !request.is_pressured() || !self.pauses.is_empty() || heavy_work(request.trees).count() < 2 {
            return None;
        }
        // O mais novo que pode ser pausado; já pausado no episódio, a escada não troca de alvo.
        let target = heavy_work(request.trees)
            .filter(|tree| may_pause_or_kill(tree, request.config).is_ok())
            .max_by_key(|tree| (tree.root_started_at_s, tree.root_pid))
            .filter(|tree| !self.paused_in_episode.contains(&tree.id))?;
        Some(PauseProposal {
            tree: TreeRef::from(target),
            other: other_heavy(request.trees, &target.id).map(TreeRef::from),
            growth_mb_per_min: target.growth_mb_per_min,
            resume_on_memory: memory_at_attention(request.classification),
        })
    }

    /// Candidatos do degrau 3: órfãos, esquecidos e duplicados que podem ser encerrados.
    fn candidates(request: &Request<'_>) -> Vec<StaleCandidate> {
        request
            .trees
            .iter()
            .filter(|tree| tree.kind == TreeKind::Work && may_pause_or_kill(tree, request.config).is_ok())
            .filter_map(|tree| {
                tree.stale.as_ref().map(|mark| StaleCandidate {
                    tree: TreeRef::from(tree),
                    mark: mark.clone(),
                    memory_bytes: tree.memory_bytes,
                    process_count: tree.process_count,
                })
            })
            .collect()
    }

    /// Degraus 2 e 3 esgotados no modo ausente: a pausa já agiu ou não tem alvo, e o degrau 3 já
    /// encerrou ou não tem candidatos.
    pub fn is_exhausted(&self, request: &Request<'_>) -> bool {
        let pause_done = !self.paused_in_episode.is_empty() || self.proposal(request).is_none_or(|p| !self.away_open(2, &p.tree.id));
        let stale_done = Self::candidates(request).iter().all(|c| !self.away_open(3, &c.tree.id));
        pause_done && stale_done
    }

    pub fn pause_view(&self, request: &Request<'_>) -> PauseStepView {
        let paused = self.pauses.values().next().map(|pause| PausedView {
            tree: pause.tree.clone(),
            other: pause.other.clone(),
            at_ms: pause.since_ms,
            until_ms: pause.until_ms,
            decided_by: pause.decided_by,
            resume_on_memory: pause.resume_on_memory,
        });
        PauseStepView {
            paused,
            proposal: self.proposal(request),
            resumed: self.resumed.clone(),
            max_mins: request.config.pause_max_mins,
        }
    }

    pub fn stale_view(&self, request: &Request<'_>) -> StaleStepView {
        StaleStepView { candidates: Self::candidates(request), done: self.last_kill.clone() }
    }

    /// "Pausar": suspende cada processo da árvore, gravando a pausa no diário antes.
    pub fn pause(&mut self, hands: &Hands<'_>, request: &Request<'_>, tree_id: &str, decided_by: Decider) -> Result<Vec<LadderEvent>, String> {
        let tree = request.find(tree_id).ok_or_else(|| "Essa árvore não existe mais.".to_string())?;
        may_pause_or_kill(tree, request.config)?;
        if self.pauses.contains_key(tree_id) {
            return Err(format!("{} já está pausado.", tree.label));
        }
        let tree_ref = TreeRef::from(tree);
        let until_ms = request.now_ms + u64::from(request.config.pause_max_mins) * 60_000;
        let mut journal = lock(hands.journal);
        if hands.halted.load(Ordering::SeqCst) {
            return Err("O app está fechando: nada foi pausado.".to_string());
        }
        let mut suspended: Vec<PauseEntry> = Vec::new();
        // A raiz primeiro: congelada, ela não cria filhos novos enquanto os outros são suspensos.
        let mut members: Vec<ProcessKey> = tree.members.iter().map(|m| m.key).collect();
        members.sort_by_key(|key| key.pid != tree.root_pid);
        for key in members {
            let entry = PauseEntry { key, tree_id: tree.id.clone(), paused_at_ms: request.now_ms, until_ms };
            let failure = match journal.record_pause(entry.clone()) {
                Err(err) => Some(format!("não deu para gravar o diário de ações ({err}); nada foi pausado")),
                Ok(()) => match hands.control.suspend(key) {
                    Ok(()) => {
                        suspended.push(entry);
                        None
                    }
                    Err(err) => {
                        let _ = journal.forget_pause(&key);
                        (!err.is_target_lost()).then_some(err.reason)
                    }
                },
            };
            if let Some(reason) = failure {
                // Pausa pela metade não fica: o que já foi suspenso é retomado.
                for entry in suspended.iter().rev() {
                    let _ = journal::resume(hands.control, entry);
                    let _ = journal.forget_pause(&entry.key);
                }
                return Err(format!("Não deu para pausar {}: {reason}.", tree.label));
            }
        }
        drop(journal);
        if suspended.is_empty() {
            return Err("Essa árvore não existe mais.".to_string());
        }
        let other = other_heavy(request.trees, tree_id).map(TreeRef::from);
        self.pauses.insert(
            tree_id.to_string(),
            ActivePause {
                tree: tree_ref.clone(),
                other: other.clone(),
                since_ms: request.now_ms,
                until_ms,
                decided_by,
                resume_on_memory: memory_at_attention(request.classification),
                keys: suspended.iter().map(|entry| entry.key).collect(),
            },
        );
        self.paused_in_episode.insert(tree_id.to_string());
        self.resumed = None;
        Ok(vec![LadderEvent::Paused { tree: tree_ref, decided_by, other, until_ms }])
    }

    fn resume_pause(&mut self, hands: &Hands<'_>, tree_id: &str, now_ms: u64, cause: ResumeCause) -> Option<LadderEvent> {
        let pause = self.pauses.remove(tree_id)?;
        let mut journal = lock(hands.journal);
        let mut error = None;
        for key in pause.keys.iter().rev() {
            if let Some(entry) = journal.pause(key).cloned() {
                error = error.or(journal::resume(hands.control, &entry));
                let _ = journal.forget_pause(key);
            }
        }
        drop(journal);
        self.resumed = Some(ResumedView { tree: pause.tree.clone(), at_ms: now_ms, cause });
        let decided_by = if cause == ResumeCause::Owner { Decider::Owner } else { Decider::Rule };
        Some(LadderEvent::Resumed { tree: pause.tree, decided_by, cause, reason: error.map(|err| err.reason) })
    }

    /// "Retomar agora" e "Retomar".
    pub fn resume(&mut self, hands: &Hands<'_>, tree_id: &str, now_ms: u64) -> Result<Vec<LadderEvent>, String> {
        let event = self
            .resume_pause(hands, tree_id, now_ms, ResumeCause::Owner)
            .ok_or_else(|| "Essa árvore não está pausada.".to_string())?;
        Ok(vec![event])
    }

    /// A cada leitura: retoma a pausa que chegou ao teto, cujo outro trabalho terminou ou cuja
    /// memória caiu abaixo da atenção. `trees` é `None` quando a leitura dos processos falhou.
    pub fn follow(&mut self, hands: &Hands<'_>, now_ms: u64, classification: Option<Classification>, trees: Option<&[WorkTree]>) -> Vec<LadderEvent> {
        let alive = |id: &str| trees.is_none_or(|trees| trees.iter().any(|tree| tree.id == id));
        let memory_calm = classification.is_some_and(|c| c.memory == MemoryState::Normal);
        let mut due: Vec<(String, Option<ResumeCause>)> = Vec::new();
        for (id, pause) in &self.pauses {
            let cause = if !alive(id) {
                None
            } else if now_ms >= pause.until_ms {
                Some(ResumeCause::Ceiling)
            } else if pause.other.as_ref().is_some_and(|other| !alive(&other.id)) {
                Some(ResumeCause::OtherFinished)
            } else if pause.resume_on_memory && memory_calm {
                Some(ResumeCause::MemoryCalm)
            } else {
                continue;
            };
            due.push((id.clone(), cause));
        }
        let mut events = Vec::new();
        for (id, cause) in due {
            match cause {
                Some(cause) => events.extend(self.resume_pause(hands, &id, now_ms, cause)),
                None => self.forget_ended(hands, &id),
            }
        }
        events
    }

    /// A árvore pausada terminou (encerrada por fora): a pausa sai do diário.
    fn forget_ended(&mut self, hands: &Hands<'_>, tree_id: &str) {
        if let Some(pause) = self.pauses.remove(tree_id) {
            let mut journal = lock(hands.journal);
            for key in &pause.keys {
                let _ = journal.forget_pause(key);
            }
        }
    }

    /// "Encerrar" (detalhe) e "Encerrar os N" (degrau 3). Na hora, confere de novo cada árvore: que
    /// ela existe com os mesmos processos, que pode ser encerrada e, no degrau 3, que continua
    /// candidata sob pressão (RULE-13).
    pub fn kill(&mut self, hands: &Hands<'_>, request: &Request<'_>, tree_ids: &[String], from_ladder: bool) -> Result<(KillReport, Vec<LadderEvent>), String> {
        self.kill_as(hands, request, tree_ids, from_ladder, Decider::Owner)
    }

    /// O encerramento do dono ou, no degrau 3 do modo ausente, o da IA conselheira validada.
    pub fn kill_as(
        &mut self,
        hands: &Hands<'_>,
        request: &Request<'_>,
        tree_ids: &[String],
        from_ladder: bool,
        decided_by: Decider,
    ) -> Result<(KillReport, Vec<LadderEvent>), String> {
        if from_ladder && !request.is_pressured() {
            return Err("A pressão passou: nada foi encerrado.".to_string());
        }
        let (report, events) = self.kill_checked(hands, request, tree_ids, from_ladder, decided_by);
        if report.killed.is_empty() {
            let reasons: Vec<String> = report.refused.iter().map(|r| format!("{}: {}", r.tree.label, r.reason)).collect();
            return Err(format!("Nada foi encerrado. {}.", reasons.join("; ")));
        }
        if from_ladder {
            self.last_kill = Some(KillDone { at_ms: request.now_ms, trees: report.killed.clone(), freed_bytes: report.freed_bytes });
        }
        Ok((report, events))
    }

    /// Confere e encerra cada árvore; o que não saiu fica no relatório com o motivo.
    fn kill_checked(&mut self, hands: &Hands<'_>, request: &Request<'_>, tree_ids: &[String], from_ladder: bool, decided_by: Decider) -> (KillReport, Vec<LadderEvent>) {
        let mut report = KillReport::default();
        let mut events = Vec::new();
        for id in tree_ids {
            let Some(tree) = request.find(id) else {
                let tree = TreeRef { id: id.clone(), label: id.clone(), project: String::new() };
                report.refused.push(KillRefusal { tree, reason: "essa árvore não existe mais".to_string() });
                continue;
            };
            let tree_ref = TreeRef::from(tree);
            let checked = may_pause_or_kill(tree, request.config).and_then(|()| {
                if from_ladder && tree.stale.is_none() {
                    Err("deixou de ser órfão, esquecido ou duplicado".to_string())
                } else {
                    Ok(())
                }
            });
            let result = checked.and_then(|()| self.terminate(hands, tree));
            match result {
                Ok(()) => {
                    let reason = tree.stale.as_ref().map(|mark| mark.reason.clone()).unwrap_or_else(|| "encerrado por você".to_string());
                    events.push(LadderEvent::Killed { tree: tree_ref.clone(), decided_by, reason, freed_bytes: tree.memory_bytes });
                    report.freed_bytes += tree.memory_bytes;
                    report.killed.push(tree_ref);
                }
                Err(reason) => {
                    events.push(LadderEvent::KillRefused { tree: tree_ref.clone(), decided_by, reason: reason.clone() });
                    report.refused.push(KillRefusal { tree: tree_ref, reason });
                }
            }
        }
        (report, events)
    }

    /// Encerra a raiz e depois o resto da árvore; cada processo é conferido pelo horário de criação.
    fn terminate(&mut self, hands: &Hands<'_>, tree: &WorkTree) -> Result<(), String> {
        let journal = lock(hands.journal);
        if hands.halted.load(Ordering::SeqCst) {
            return Err("o app está fechando".to_string());
        }
        let root = tree.members.iter().find(|m| m.key.pid == tree.root_pid).ok_or_else(|| "a raiz já terminou".to_string())?;
        let others: Vec<ProcessKey> = tree.members.iter().filter(|m| m.key.pid != tree.root_pid).map(|m| m.key).collect();
        terminate_members(hands.control, root.key, &others).map_err(|err| err.reason)?;
        drop(journal);
        self.forget_ended(hands, &tree.id);
        Ok(())
    }
}

/// Encerra a raiz e depois o resto; cada processo é conferido pelo horário de criação. Um alvo que
/// mudou, terminou ou foi recusado na raiz não é encerrado, e o motivo volta (RULE-13).
pub fn terminate_members(control: &dyn ProcessControl, root: ProcessKey, others: &[ProcessKey]) -> Result<(), ControlError> {
    control.terminate(root)?;
    for key in others {
        let _ = control.terminate(*key);
    }
    Ok(())
}

/// RULE-01 e RULE-02: pausar e encerrar nunca valem para o Play, os bancos, as CLIs de agente e o
/// "nunca tocar" do dono, em nenhum processo da árvore. O freio continua permitido.
pub fn may_pause_or_kill(tree: &WorkTree, config: &PressureConfig) -> Result<(), String> {
    if let Some(guard) = &tree.guard {
        return Err(format!("Protegido por padrão ({guard}): nunca é pausado nem encerrado. Só o freio é permitido."));
    }
    if tree.kind != TreeKind::Work {
        return Err("Só árvores de trabalho podem ser pausadas ou encerradas.".to_string());
    }
    let protected = tree
        .members
        .iter()
        .find_map(|m| config.never_touch_for(&m.name, m.exe.as_deref(), m.cwd.as_deref()));
    if let Some(item) = protected {
        return Err(format!("\"{}\" está na sua lista \"nunca tocar\". Só o freio é permitido.", item.label()));
    }
    Ok(())
}
