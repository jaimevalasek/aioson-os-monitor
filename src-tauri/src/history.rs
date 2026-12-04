//! Histórico e auditoria em JSON Lines na pasta de dados (`%APPDATA%`, AC-33): cada lote numa
//! linha de `history.jsonl`; cada saída da quarentena (restaurar, apagar agora, expirar, AC-36) em
//! `quarantine-log.jsonl`; a auditoria de cada item, as leituras de espaço e os tokens de cada
//! chamada da revisão por IA em `audit.jsonl`.
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::ai::{AiReviewState, AiStatus, Attempt};
use crate::batch::{BatchItem, BatchStatus, BatchView, ConfirmedBatch, ItemOutcome, ItemStatus};
use crate::monitor::DiskStatus;
use crate::monitor::crossing::DiskState;
use crate::quarantine::index::QuarantineRecord;
use crate::scan::ScanTrigger;
use crate::settings::AiProvider;

pub const HISTORY_FILE: &str = "history.jsonl";
pub const QUARANTINE_LOG_FILE: &str = "quarantine-log.jsonl";
pub const AUDIT_FILE: &str = "audit.jsonl";
/// Uma leitura de espaço entra no log ao mudar de estado, ao variar 1 GB ou a cada hora.
const READING_EVERY_MS: i64 = 60 * 60 * 1000;
const READING_DELTA_BYTES: u64 = 1024 * 1024 * 1024;

fn append_line<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut line = serde_json::to_string(value).map_err(io::Error::other)?;
    line.push('\n');
    OpenOptions::new().create(true).append(true).open(path)?.write_all(line.as_bytes())
}

/// Registra um lote terminado.
pub fn append_batch(data_dir: &Path, view: &BatchView) -> io::Result<()> {
    append_line(&data_dir.join(HISTORY_FILE), view)
}

/// Lotes do Histórico, do mais recente ao mais antigo; linhas ilegíveis são ignoradas.
pub fn read_batches(data_dir: &Path) -> Vec<BatchView> {
    let Ok(file) = fs::File::open(data_dir.join(HISTORY_FILE)) else { return Vec::new() };
    let mut batches: Vec<BatchView> = BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect();
    batches.reverse();
    batches
}

pub fn has_batch(data_dir: &Path, id: &str) -> bool {
    read_batches(data_dir).iter().any(|batch| batch.id == id)
}

/// Como um item saiu da quarentena.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuarantineEventKind {
    Restored,
    /// Voltou em parte: os conflitos ficaram na quarentena.
    PartlyRestored,
    Purged,
    Expired,
}

/// Uma saída da quarentena no Histórico.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarantineEvent {
    pub at_ms: i64,
    pub kind: QuarantineEventKind,
    pub record_id: String,
    pub batch_id: String,
    pub rule: String,
    pub path: String,
    pub label: Option<String>,
    /// Tamanho do item na quarentena; ao restaurar, o que voltou.
    pub size_bytes: u64,
    pub conflicts: usize,
    /// Data de expiração fixada na confirmação do lote.
    pub expires_at_ms: i64,
}

impl QuarantineEvent {
    /// `restored_bytes` vale para restaurar; nas remoções, o tamanho é o do item.
    pub fn new(at_ms: i64, kind: QuarantineEventKind, record: &QuarantineRecord, restored_bytes: u64, conflicts: usize) -> Self {
        let size_bytes = match kind {
            QuarantineEventKind::Restored | QuarantineEventKind::PartlyRestored => restored_bytes,
            QuarantineEventKind::Purged | QuarantineEventKind::Expired => record.size_bytes,
        };
        Self {
            at_ms,
            kind,
            record_id: record.id.clone(),
            batch_id: record.batch_id.clone(),
            rule: record.rule.clone(),
            path: record.path.clone(),
            label: record.label.clone(),
            size_bytes,
            conflicts,
            expires_at_ms: record.expires_at_ms,
        }
    }
}

/// Registra a saída no Histórico e na auditoria.
pub fn record_quarantine(data_dir: &Path, event: &QuarantineEvent) {
    let _ = append_line(&data_dir.join(QUARANTINE_LOG_FILE), event);
    audit(
        data_dir,
        event.at_ms,
        &AuditEvent::Quarantine { event: event.kind, path: &event.path, rule: &event.rule, size_bytes: event.size_bytes },
    );
}

/// Saídas da quarentena, da mais recente à mais antiga; linhas ilegíveis são ignoradas.
pub fn read_quarantine_events(data_dir: &Path) -> Vec<QuarantineEvent> {
    let Ok(file) = fs::File::open(data_dir.join(QUARANTINE_LOG_FILE)) else { return Vec::new() };
    let mut events: Vec<QuarantineEvent> = BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect();
    events.reverse();
    events
}

/// Um evento do log de auditoria.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum AuditEvent<'a> {
    #[serde(rename_all = "camelCase")]
    BatchConfirmed { batch: &'a str, trigger: ScanTrigger, items: usize, estimated_bytes: u64 },
    #[serde(rename_all = "camelCase")]
    Item {
        batch: &'a str,
        rule: &'a str,
        path: &'a str,
        entries: usize,
        status: ItemStatus,
        reason: Option<&'a str>,
        freed_bytes: Option<u64>,
    },
    #[serde(rename_all = "camelCase")]
    BatchFinished { batch: &'a str, status: BatchStatus, freed_bytes: u64 },
    #[serde(rename_all = "camelCase")]
    Reading { free_bytes: u64, total_bytes: u64, state: DiskState },
    #[serde(rename_all = "camelCase")]
    Quarantine { event: QuarantineEventKind, path: &'a str, rule: &'a str, size_bytes: u64 },
    /// Uma chamada à IA: provedor, resultado, tokens (custo da IA no PRD) e chamadas de ferramenta.
    #[serde(rename_all = "camelCase")]
    AiReview {
        report_started_at_ms: i64,
        provider: AiProvider,
        accepted: bool,
        failure: Option<&'a str>,
        duration_ms: u64,
        sent_items: usize,
        not_sent_items: usize,
        reviewed_items: usize,
        input_tokens: Option<u64>,
        cached_input_tokens: Option<u64>,
        output_tokens: Option<u64>,
        cost_usd: Option<f64>,
        tool_calls: usize,
    },
}

impl<'a> AuditEvent<'a> {
    pub fn batch_confirmed(batch: &'a ConfirmedBatch) -> Self {
        Self::BatchConfirmed {
            batch: batch.id(),
            trigger: batch.trigger(),
            items: batch.items().len(),
            estimated_bytes: batch.items().iter().map(|item| item.estimated_bytes).sum(),
        }
    }

    pub fn item(batch: &'a str, item: &'a BatchItem, outcome: &'a ItemOutcome) -> Self {
        Self::Item {
            batch,
            rule: &item.rule,
            path: &item.path,
            entries: item.entries.len(),
            status: outcome.status,
            reason: outcome.reason.as_deref(),
            freed_bytes: outcome.freed_bytes,
        }
    }

    pub fn batch_finished(view: &'a BatchView) -> Self {
        Self::BatchFinished { batch: &view.id, status: view.status, freed_bytes: view.freed_bytes }
    }

    pub fn ai_review(report_started_at_ms: i64, attempt: &'a Attempt, state: &AiReviewState) -> Self {
        let accepted = attempt.failure.is_none() && state.status == AiStatus::Done;
        let usage = attempt.usage.as_ref();
        Self::AiReview {
            report_started_at_ms,
            provider: attempt.provider,
            accepted,
            failure: attempt.failure.as_deref(),
            duration_ms: attempt.duration_ms,
            sent_items: state.sent_count,
            not_sent_items: state.not_sent_count,
            reviewed_items: if accepted { state.reviewed_count } else { 0 },
            input_tokens: usage.map(|u| u.input_tokens),
            cached_input_tokens: usage.map(|u| u.cached_input_tokens),
            output_tokens: usage.map(|u| u.output_tokens),
            cost_usd: usage.and_then(|u| u.cost_usd),
            tool_calls: attempt.tool_calls,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditLine<'a> {
    at_ms: i64,
    #[serde(flatten)]
    event: &'a AuditEvent<'a>,
}

/// Acrescenta ao log de auditoria; uma falha de gravação não interrompe o que está sendo feito.
pub fn audit(data_dir: &Path, at_ms: i64, event: &AuditEvent<'_>) {
    let _ = append_line(&data_dir.join(AUDIT_FILE), &AuditLine { at_ms, event });
}

#[derive(Debug, Clone, Copy)]
struct LoggedReading {
    at_ms: i64,
    free_bytes: u64,
    state: DiskState,
}

/// Leituras de espaço no log, sem uma linha a cada leitura do monitor.
#[derive(Default)]
pub struct ReadingLog {
    last: Mutex<Option<LoggedReading>>,
}

impl ReadingLog {
    pub fn record(&self, data_dir: &Path, status: &DiskStatus) {
        let at_ms = status.read_at_ms as i64;
        let mut last = self.last.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let is_due = last.is_none_or(|prev| {
            prev.state != status.state
                || at_ms - prev.at_ms >= READING_EVERY_MS
                || prev.free_bytes.abs_diff(status.free_bytes) >= READING_DELTA_BYTES
        });
        if !is_due {
            return;
        }
        audit(
            data_dir,
            at_ms,
            &AuditEvent::Reading { free_bytes: status.free_bytes, total_bytes: status.total_bytes, state: status.state },
        );
        *last = Some(LoggedReading { at_ms, free_bytes: status.free_bytes, state: status.state });
    }
}
