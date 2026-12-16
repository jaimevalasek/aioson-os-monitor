//! Lote de limpeza (CAP-execution): a proposta mostrada no modal, o lote confirmado e o estado de
//! cada item. Só `BatchProposal::confirm`, com o id da proposta que o modal mostrou, cria um
//! `ConfirmedBatch`, e o executor só aceita esse tipo (RULE-01, AC-24). A única exceção é
//! `ConfirmedBatch::automatic`, o lote da limpeza automática do regenerável (RULE-06 da
//! `resource-pressure-guard`), com origem própria e só itens regeneráveis sem elevação.
pub mod actions;
pub mod executor;
pub mod journal;
pub mod revalidate;
pub mod service;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::i18n;
use crate::quarantine::{self, QuarantinePlan, QuarantineTarget};
use crate::scan::catalog::{self, Category};
use crate::scan::service::now_ms;
use crate::scan::residues;
use crate::scan::{Candidate, ScanReport, ScanTrigger};

/// Quem criou o lote: a confirmação do dono no modal ou a limpeza automática do regenerável.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatchOrigin {
    #[default]
    Manual,
    Automatic,
}

/// O que o executor faz com o item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemAction {
    /// Apaga as entradas de vez.
    Delete,
    /// Apaga com permissão de administrador, num processo à parte (RULE-09).
    Elevated,
    /// Roda o comando oficial da ferramenta (RULE-10).
    Command,
    /// Vai para a quarentena: copia, confere e só então apaga a origem (RULE-06).
    Quarantine,
}

impl ItemAction {
    pub(crate) fn for_candidate(candidate: &Candidate) -> Self {
        if candidate.category == Category::Uncertain {
            Self::Quarantine
        } else if candidate.rule == catalog::WINDOWS_TEMP {
            Self::Elevated
        } else if candidate.via.is_some() {
            Self::Command
        } else {
            Self::Delete
        }
    }

    /// Ordem de execução: a elevação é pedida uma vez para os itens que precisam dela (AC-55) e o
    /// comando do pnpm roda depois dos `node_modules` do mesmo lote (AC-27).
    fn rank(self) -> u8 {
        match self {
            Self::Delete => 0,
            Self::Quarantine => 1,
            Self::Elevated => 2,
            Self::Command => 3,
        }
    }
}

/// Um item do lote, com as entradas da varredura que ele trata (RULE-05: nada além delas).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchItem {
    pub candidate_id: String,
    pub rule: String,
    pub category: Category,
    pub action: ItemAction,
    pub path: String,
    pub label: Option<String>,
    pub entries: Vec<PathBuf>,
    #[serde(default)]
    pub(crate) entry_stamps: Vec<Option<crate::scan::walker::EntryStamp>>,
    pub estimated_bytes: u64,
    pub via: Option<String>,
    pub command_line: Option<String>,
    /// Raiz do projeto do item e se ele já estava ativo na varredura.
    pub project_root: Option<String>,
    pub was_active: bool,
    #[serde(default)]
    pub older_than_days: Option<u32>,
    /// A IA rebaixou o item de apagar de vez para a quarentena (AC-53).
    #[serde(default)]
    pub demoted_by_ai: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub residue_evidence: Option<residues::Evidence>,
}

impl BatchItem {
    fn from_candidate(candidate: &Candidate) -> Self {
        let action = ItemAction::for_candidate(candidate);
        let command_line = (action == ItemAction::Command)
            .then(|| actions::tool_command(candidate.rule, &candidate.path, candidate.via))
            .flatten()
            .map(|command| command.display());
        Self {
            candidate_id: candidate.id.clone(),
            rule: candidate.rule.to_string(),
            category: candidate.category,
            action,
            path: candidate.path.clone(),
            label: candidate.label.clone(),
            entries: candidate.entries.clone(),
            entry_stamps: candidate.entry_stamps.clone(),
            estimated_bytes: candidate.size_bytes,
            via: candidate.via.map(str::to_string),
            command_line,
            project_root: candidate.project.as_ref().map(|p| p.root.clone()),
            was_active: candidate.is_active,
            older_than_days: candidate.older_than_days,
            demoted_by_ai: candidate.is_demoted_by_ai(),
            residue_evidence: candidate.residue.as_ref().and_then(|r| r.evidence.clone()),
        }
    }
}

/// Ordena os itens para a execução, mantendo a ordem da lista dentro de cada ação.
pub fn order_items(items: &mut [BatchItem]) {
    items.sort_by_key(|item| item.action.rank());
}

fn epoch_nanos() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

static NEXT_BATCH: AtomicU64 = AtomicU64::new(0);

/// Id do lote (FNV-1a do instante, do processo, de um contador e dos itens).
fn new_batch_id(ids: &[String]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let seed = format!("{}:{}:{}", epoch_nanos(), std::process::id(), NEXT_BATCH.fetch_add(1, Ordering::SeqCst));
    for byte in seed.bytes().chain(ids.iter().flat_map(|id| id.bytes().chain([0]))) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// O lote como o modal o mostra, montado só a partir do relatório da varredura (nunca de caminhos da tela).
#[derive(Debug, Clone)]
pub struct BatchProposal {
    id: String,
    scan_started_at_ms: i64,
    trigger: ScanTrigger,
    active_project_days: u32,
    items: Vec<BatchItem>,
    quarantine: QuarantineTarget,
}

pub(crate) fn split_bytes(items: impl Iterator<Item = (ItemAction, u64)>) -> (u64, u64) {
    items.fold((0, 0), |(immediate, held), (action, bytes)| {
        if action == ItemAction::Quarantine { (immediate, held + bytes) } else { (immediate + bytes, held) }
    })
}

impl BatchProposal {
    /// Monta o lote com os itens marcados (`ids`) do relatório; recusa item protegido ou que não está nele.
    /// `quarantine` é o destino e a retenção das configurações de agora, que o modal mostra.
    pub fn from_report(report: &ScanReport, ids: &[String], quarantine: QuarantineTarget) -> Result<Self, String> {
        let mut seen = HashSet::new();
        let mut items = Vec::new();
        for id in ids.iter().filter(|id| seen.insert(id.as_str())) {
            let candidate = report
                .candidates
                .iter()
                .find(|c| &c.id == id)
                .ok_or_else(|| i18n::t("batch_exec.error.item_gone"))?;
            if candidate.protection.is_some() || !matches!(candidate.category, Category::Regenerable | Category::Uncertain)
                || (residues::is_residue(candidate.rule)
                    && (candidate.category != Category::Uncertain
                        || !candidate.residue.as_ref().is_some_and(|r| r.verified && r.evidence.is_some())))
            {
                return Err(i18n::t_with("batch_exec.error.item_protected", &[("path", &candidate.path)]));
            }
            items.push(BatchItem::from_candidate(candidate));
        }
        if items.is_empty() {
            return Err(i18n::t("batch_exec.error.nothing_selected"));
        }
        order_items(&mut items);
        Ok(Self {
            id: new_batch_id(ids),
            scan_started_at_ms: report.started_at_ms,
            trigger: report.trigger,
            active_project_days: report.active_project_days,
            items,
            quarantine,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn view(&self) -> ProposalView {
        let items: Vec<ItemView> = self.items.iter().map(ItemView::waiting).collect();
        let (quarantine, delete): (Vec<&BatchItem>, Vec<&BatchItem>) =
            self.items.iter().partition(|item| item.action == ItemAction::Quarantine);
        let (delete_bytes, quarantine_bytes) = split_bytes(self.items.iter().map(|item| (item.action, item.estimated_bytes)));
        let quarantine_note = (!quarantine.is_empty())
            .then(|| quarantine::destination_problem(&self.quarantine.dir, quarantine_bytes, &quarantine::system_free_space))
            .flatten();
        ProposalView {
            id: self.id.clone(),
            report_started_at_ms: self.scan_started_at_ms,
            total_bytes: self.items.iter().map(|item| item.estimated_bytes).sum(),
            delete_count: delete.len(),
            delete_bytes,
            quarantine_count: quarantine.len(),
            quarantine_bytes,
            quarantine_dir: self.quarantine.dir.display().to_string(),
            quarantine_retention_days: self.quarantine.retention_days,
            quarantine_expires_at_ms: quarantine::expires_at(now_ms(), self.quarantine.retention_days),
            quarantine_note,
            items,
        }
    }

    /// A confirmação do modal: só vale com o id da proposta que o modal mostrou (AC-24). Destino e
    /// expiração da quarentena ficam fixos aqui (RULE-16).
    pub fn confirm(self, shown_id: &str, confirmed_at_ms: i64) -> Result<ConfirmedBatch, String> {
        if shown_id != self.id {
            return Err(i18n::t("batch_exec.error.proposal_mismatch"));
        }
        Ok(ConfirmedBatch {
            quarantine: self.quarantine.plan(confirmed_at_ms),
            origin: BatchOrigin::Manual,
            id: self.id,
            confirmed_at_ms,
            scan_started_at_ms: self.scan_started_at_ms,
            trigger: self.trigger,
            active_project_days: self.active_project_days,
            items: self.items,
        })
    }
}

/// Lote confirmado no modal ou criado pela limpeza automática. Sem construtor público além de
/// [`BatchProposal::confirm`] e [`ConfirmedBatch::automatic`].
#[derive(Debug)]
pub struct ConfirmedBatch {
    id: String,
    origin: BatchOrigin,
    confirmed_at_ms: i64,
    scan_started_at_ms: i64,
    trigger: ScanTrigger,
    active_project_days: u32,
    items: Vec<BatchItem>,
    quarantine: QuarantinePlan,
}

impl ConfirmedBatch {
    /// O lote da limpeza automática (RULE-06): os itens `ids` do relatório, todos regeneráveis
    /// depois da IA, sem proteção e apagados de vez ou pelo comando oficial, nunca com elevação nem
    /// para a quarentena. Qualquer outro item recusa o lote inteiro. A seleção vem de
    /// `pressure::autoclean::select`; esta é a última barreira antes do executor.
    pub fn automatic(report: &ScanReport, ids: &[String], quarantine: QuarantineTarget, created_at_ms: i64) -> Result<Self, String> {
        let mut seen = HashSet::new();
        let mut items = Vec::new();
        for id in ids.iter().filter(|id| seen.insert(id.as_str())) {
            let candidate = report
                .candidates
                .iter()
                .find(|c| &c.id == id)
                .ok_or_else(|| i18n::t("batch_exec.error.auto_item_gone"))?;
            let item = BatchItem::from_candidate(candidate);
            let is_allowed = !residues::is_residue(candidate.rule)
                && candidate.category == Category::Regenerable
                && candidate.protection.is_none()
                && matches!(item.action, ItemAction::Delete | ItemAction::Command);
            if !is_allowed {
                return Err(i18n::t_with("batch_exec.error.auto_refused", &[("path", &candidate.path)]));
            }
            items.push(item);
        }
        if items.is_empty() {
            return Err(i18n::t("batch_exec.error.auto_empty"));
        }
        order_items(&mut items);
        Ok(Self {
            id: new_batch_id(ids),
            origin: BatchOrigin::Automatic,
            confirmed_at_ms: created_at_ms,
            scan_started_at_ms: report.started_at_ms,
            trigger: report.trigger,
            active_project_days: report.active_project_days,
            items,
            quarantine: quarantine.plan(created_at_ms),
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn origin(&self) -> BatchOrigin {
        self.origin
    }

    pub fn items(&self) -> &[BatchItem] {
        &self.items
    }

    pub fn confirmed_at_ms(&self) -> i64 {
        self.confirmed_at_ms
    }

    pub fn scan_started_at_ms(&self) -> i64 {
        self.scan_started_at_ms
    }

    pub fn trigger(&self) -> ScanTrigger {
        self.trigger
    }

    pub fn active_project_days(&self) -> u32 {
        self.active_project_days
    }

    pub fn quarantine(&self) -> &QuarantinePlan {
        &self.quarantine
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemStatus {
    Waiting,
    Running,
    Done,
    Skipped,
    Failed,
    NotProcessed,
}

/// Passo em andamento de um item; o diário grava cada um antes de executá-lo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemStep {
    Revalidating,
    Deleting,
    Command,
    Elevating,
    /// Quarentena: copiando para o destino.
    Copying,
    /// Quarentena: conferindo a cópia com a origem.
    Verifying,
    /// Quarentena: apagando a origem depois da cópia conferida.
    DeletingSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatchStatus {
    Running,
    Done,
    Cancelled,
    Interrupted,
}

/// Resultado final de um item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemOutcome {
    #[serde(default)]
    pub transferred_bytes: u64,
    pub status: ItemStatus,
    pub reason: Option<String>,
    /// Espaço que o C: ganhou durante o item (medido antes e depois).
    pub freed_bytes: Option<u64>,
}

impl ItemOutcome {
    pub fn skipped(reason: impl Into<String>) -> Self {
        Self { transferred_bytes: 0, status: ItemStatus::Skipped, reason: Some(reason.into()), freed_bytes: None }
    }

    pub fn failed(reason: impl Into<String>, freed_bytes: Option<u64>) -> Self {
        Self { transferred_bytes: 0, status: ItemStatus::Failed, reason: Some(reason.into()), freed_bytes }
    }

    pub fn not_processed(reason: impl Into<String>) -> Self {
        Self { transferred_bytes: 0, status: ItemStatus::NotProcessed, reason: Some(reason.into()), freed_bytes: None }
    }

    pub fn done(note: Option<String>, freed_bytes: Option<u64>) -> Self {
        Self { transferred_bytes: 0, status: ItemStatus::Done, reason: note, freed_bytes }
    }
}

/// Um item como a tela de execução e o Histórico o mostram.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    pub candidate_id: String,
    pub rule: String,
    pub category: Category,
    pub action: ItemAction,
    pub path: String,
    pub label: Option<String>,
    pub estimated_bytes: u64,
    pub freed_bytes: Option<u64>,
    pub status: ItemStatus,
    pub step: Option<ItemStep>,
    pub reason: Option<String>,
    pub via: Option<String>,
    pub command_line: Option<String>,
    #[serde(default)]
    pub demoted_by_ai: bool,
}

impl ItemView {
    pub fn waiting(item: &BatchItem) -> Self {
        Self {
            candidate_id: item.candidate_id.clone(),
            rule: item.rule.clone(),
            category: item.category,
            action: item.action,
            path: item.path.clone(),
            label: item.label.clone(),
            estimated_bytes: item.estimated_bytes,
            freed_bytes: None,
            status: ItemStatus::Waiting,
            step: None,
            reason: None,
            via: item.via.clone(),
            command_line: item.command_line.clone(),
            demoted_by_ai: item.demoted_by_ai,
        }
    }

    pub fn apply(&mut self, outcome: &ItemOutcome) {
        self.status = outcome.status;
        self.reason.clone_from(&outcome.reason);
        self.freed_bytes = outcome.freed_bytes;
        self.step = None;
    }
}

/// O lote como a tela de execução o acompanha e o Histórico o guarda.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchView {
    pub id: String,
    /// Lote confirmado pelo dono ou da limpeza automática; linhas antigas leem como manual.
    #[serde(default)]
    pub origin: BatchOrigin,
    pub status: BatchStatus,
    pub trigger: ScanTrigger,
    pub confirmed_at_ms: i64,
    pub finished_at_ms: Option<i64>,
    pub free_before_bytes: Option<u64>,
    pub free_after_bytes: Option<u64>,
    /// Espaço liberado no C:, medido antes e depois do lote (AC-25).
    pub freed_bytes: u64,
    /// Total enviado à quarentena (AC-25).
    #[serde(default)]
    pub quarantined_bytes: u64,
    pub cancel_requested: bool,
    pub items: Vec<ItemView>,
    /// Quando o app fechou no meio do lote (AC-32).
    pub interrupted_at_ms: Option<i64>,
    /// O que foi feito com o item em andamento ao reabrir.
    pub recovery: Option<String>,
}

impl BatchView {
    pub fn new(id: &str, trigger: ScanTrigger, confirmed_at_ms: i64, items: &[BatchItem]) -> Self {
        Self {
            id: id.to_string(),
            origin: BatchOrigin::Manual,
            status: BatchStatus::Running,
            trigger,
            confirmed_at_ms,
            finished_at_ms: None,
            free_before_bytes: None,
            free_after_bytes: None,
            freed_bytes: 0,
            quarantined_bytes: 0,
            cancel_requested: false,
            items: items.iter().map(ItemView::waiting).collect(),
            interrupted_at_ms: None,
            recovery: None,
        }
    }

    pub fn for_batch(batch: &ConfirmedBatch) -> Self {
        Self { origin: batch.origin, ..Self::new(&batch.id, batch.trigger, batch.confirmed_at_ms, &batch.items) }
    }

    /// Keep the legacy nonnegative counter for existing consumers. The UI uses the raw readings.
    pub fn finish(&mut self, status: BatchStatus, free_after: Option<u64>, finished_at_ms: i64) {
        self.status = status;
        self.free_after_bytes = free_after;
        self.finished_at_ms = Some(finished_at_ms);
        self.freed_bytes = match (self.free_before_bytes, free_after) {
            (Some(before), Some(after)) => after.saturating_sub(before),
            _ => 0,
        };
    }

    /// Candidatos que saíram de fato (os pulados e falhos continuam na lista).
    pub fn done_candidate_ids(&self) -> Vec<String> {
        self.items
            .iter()
            .filter(|item| item.status == ItemStatus::Done)
            .map(|item| item.candidate_id.clone())
            .collect()
    }
}

/// A proposta como o modal a mostra (AC-23).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalView {
    pub id: String,
    pub report_started_at_ms: i64,
    pub items: Vec<ItemView>,
    pub total_bytes: u64,
    pub delete_count: usize,
    pub delete_bytes: u64,
    pub quarantine_count: usize,
    pub quarantine_bytes: u64,
    /// Destino e retenção que valem para este lote ("Restaurável por 7 dias") e a data de saída prevista.
    pub quarantine_dir: String,
    pub quarantine_retention_days: u32,
    pub quarantine_expires_at_ms: i64,
    /// Por que os itens incertos serão pulados (destino indisponível ou sem espaço, AC-29).
    pub quarantine_note: Option<String>,
}
