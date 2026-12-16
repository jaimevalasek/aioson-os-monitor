//! Diário do lote na pasta de dados (AC-32): cada passo é gravado e sincronizado no disco antes de
//! ser executado. Se o app fechar no meio, a próxima abertura sabe o estado de cada item e qual
//! estava em andamento. A compactação do disco do Docker grava o próprio passo aqui também (AC-41).
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{BatchItem, BatchOrigin, BatchStatus, ConfirmedBatch, ItemOutcome, ItemStep};
use crate::quarantine::QuarantinePlan;
use crate::scan::ScanTrigger;

pub const JOURNAL_FILE: &str = "batch-journal.jsonl";

/// Uma linha do diário (JSON Lines).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum JournalLine {
    #[serde(rename_all = "camelCase")]
    Batch {
        id: String,
        trigger: ScanTrigger,
        confirmed_at_ms: i64,
        scan_started_at_ms: i64,
        active_project_days: u32,
        free_before_bytes: Option<u64>,
        items: Vec<BatchItem>,
        /// Destino e expiração da quarentena fixados na confirmação.
        #[serde(default)]
        quarantine: Option<QuarantinePlan>,
        /// O lote automático continua automático depois de uma retomada.
        #[serde(default)]
        origin: BatchOrigin,
    },
    #[serde(rename_all = "camelCase")]
    Step { index: usize, step: ItemStep, at_ms: i64 },
    #[serde(rename_all = "camelCase")]
    Result { index: usize, outcome: ItemOutcome },
    Eligible { index: usize, positions: Vec<usize> },
    #[serde(rename_all = "camelCase")]
    End { status: BatchStatus },
}

pub fn journal_path(data_dir: &Path) -> PathBuf {
    data_dir.join(JOURNAL_FILE)
}

/// Diário aberto de um lote em execução.
pub struct Journal {
    file: File,
    path: PathBuf,
}

impl Journal {
    /// Começa o diário com o lote inteiro (itens e entradas), antes de qualquer passo.
    pub fn start(data_dir: &Path, batch: &ConfirmedBatch, free_before_bytes: Option<u64>) -> io::Result<Self> {
        fs::create_dir_all(data_dir)?;
        let path = journal_path(data_dir);
        let file = File::create(&path)?;
        let mut journal = Self { file, path };
        journal.write(&JournalLine::Batch {
            id: batch.id().to_string(),
            trigger: batch.trigger(),
            confirmed_at_ms: batch.confirmed_at_ms(),
            scan_started_at_ms: batch.scan_started_at_ms(),
            active_project_days: batch.active_project_days(),
            free_before_bytes,
            items: batch.items().to_vec(),
            quarantine: Some(batch.quarantine().clone()),
            origin: batch.origin(),
        })?;
        Ok(journal)
    }

    pub fn write(&mut self, line: &JournalLine) -> io::Result<()> {
        let mut text = serde_json::to_string(line).map_err(io::Error::other)?;
        text.push('\n');
        self.file.write_all(text.as_bytes())?;
        self.file.sync_data()
    }

    pub fn step(&mut self, index: usize, step: ItemStep, at_ms: i64) -> io::Result<()> {
        self.write(&JournalLine::Step { index, step, at_ms })
    }

    pub fn result(&mut self, index: usize, outcome: &ItemOutcome) -> io::Result<()> {
        self.write(&JournalLine::Result { index, outcome: outcome.clone() })
    }

    pub fn end(&mut self, status: BatchStatus) -> io::Result<()> {
        self.write(&JournalLine::End { status })
    }

    /// O lote está no Histórico: o diário não é mais necessário.
    pub fn remove(self) -> io::Result<()> {
        drop(self.file);
        fs::remove_file(&self.path)
    }
}

/// Um lote como o diário o descreve.
#[derive(Debug, Clone)]
pub struct JournalState {
    pub id: String,
    pub origin: BatchOrigin,
    pub trigger: ScanTrigger,
    pub confirmed_at_ms: i64,
    pub scan_started_at_ms: i64,
    pub active_project_days: u32,
    pub free_before_bytes: Option<u64>,
    pub items: Vec<BatchItem>,
    pub quarantine: Option<QuarantinePlan>,
    pub outcomes: Vec<Option<ItemOutcome>>,
    /// Item cujo último passo gravado não tem resultado: estava em andamento.
    pub in_progress: Option<(usize, ItemStep)>,
    /// Hora do último passo gravado.
    pub last_at_ms: Option<i64>,
    /// Presente quando o lote terminou (faltou só registrar ou apagar o diário).
    pub end: Option<BatchStatus>,
}

/// Lê o diário deixado na pasta de dados. Uma linha cortada no fim (queda durante a gravação) é ignorada.
pub fn read(data_dir: &Path) -> Option<JournalState> {
    let file = File::open(journal_path(data_dir)).ok()?;
    let mut lines = BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str::<JournalLine>(&line).ok());
    let Some(JournalLine::Batch { id, trigger, confirmed_at_ms, scan_started_at_ms, active_project_days, free_before_bytes, items, quarantine, origin }) =
        lines.next()
    else {
        return None;
    };
    let mut state = JournalState {
        id,
        origin,
        trigger,
        confirmed_at_ms,
        scan_started_at_ms,
        active_project_days,
        free_before_bytes,
        outcomes: vec![None; items.len()],
        items,
        quarantine,
        in_progress: None,
        last_at_ms: None,
        end: None,
    };
    for line in lines {
        match line {
            JournalLine::Step { index, step, at_ms } if index < state.items.len() => {
                state.in_progress = Some((index, step));
                state.last_at_ms = Some(at_ms);
            }
            JournalLine::Eligible { index, positions } if index < state.items.len() => {
                let item = &mut state.items[index];
                let entries = std::mem::take(&mut item.entries);
                let stamps = std::mem::take(&mut item.entry_stamps);
                for position in positions {
                    if let Some(path) = entries.get(position) {
                        item.entries.push(path.clone());
                        item.entry_stamps.push(stamps.get(position).copied().flatten());
                    }
                }
            }
            JournalLine::Result { index, outcome } if index < state.items.len() => {
                state.outcomes[index] = Some(outcome);
                if state.in_progress.is_some_and(|(current, _)| current == index) {
                    state.in_progress = None;
                }
            }
            JournalLine::End { status } => state.end = Some(status),
            _ => {}
        }
    }
    Some(state)
}

/// Apaga o diário (ilegível ou já tratado).
pub fn discard(data_dir: &Path) {
    let _ = fs::remove_file(journal_path(data_dir));
}

pub const COMPACTION_FILE: &str = "docker-compaction.json";

/// Compactação do disco do Docker em andamento (AC-41, BR-19): gravada antes de pedir o UAC, para
/// a próxima abertura conferir que o disco foi desanexado e mostrar o resultado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactionRecord {
    pub path: PathBuf,
    pub started_at_ms: i64,
    pub before_bytes: Option<u64>,
}

pub fn write_compaction(data_dir: &Path, record: &CompactionRecord) -> io::Result<()> {
    fs::create_dir_all(data_dir)?;
    let text = serde_json::to_string(record).map_err(io::Error::other)?;
    let mut file = File::create(data_dir.join(COMPACTION_FILE))?;
    file.write_all(text.as_bytes())?;
    file.sync_data()
}

pub fn read_compaction(data_dir: &Path) -> Option<CompactionRecord> {
    let text = fs::read_to_string(data_dir.join(COMPACTION_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn clear_compaction(data_dir: &Path) {
    let _ = fs::remove_file(data_dir.join(COMPACTION_FILE));
}
