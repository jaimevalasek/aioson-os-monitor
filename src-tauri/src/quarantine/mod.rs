//! Quarentena no `D:` (CAP-quarantine): os itens incertos do lote são copiados, conferidos e só
//! então apagados da origem (RULE-06); ficam restauráveis até a data fixada na confirmação do lote
//! e saem do destino nessa data (RULE-16). O índice fica na pasta de dados e cada lote deixa um
//! manifesto no destino.
pub mod expiry;
pub mod index;
pub mod restore;
pub mod service;
pub mod transfer;

use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf, Prefix};

use serde::{Deserialize, Serialize};

use crate::i18n::{self, decimal};
use crate::monitor::crossing::BYTES_PER_GB;
use crate::monitor::disk;
use crate::scan::project::DAY_MS;
use index::{QuarantineRecord, RecordState};

/// Destino e retenção das configurações no momento em que o modal do lote é montado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarantineTarget {
    pub dir: PathBuf,
    pub retention_days: u32,
}

impl QuarantineTarget {
    /// Fixa destino e expiração na confirmação do lote (RULE-16).
    pub fn plan(&self, confirmed_at_ms: i64) -> QuarantinePlan {
        QuarantinePlan {
            dir: self.dir.clone(),
            retention_days: self.retention_days,
            expires_at_ms: expires_at(confirmed_at_ms, self.retention_days),
        }
    }
}

/// Destino e expiração de um lote confirmado; mudar as configurações depois não os altera.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarantinePlan {
    pub dir: PathBuf,
    pub retention_days: u32,
    pub expires_at_ms: i64,
}

/// Um caminho do item na origem e onde a cópia dele fica no destino.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredEntry {
    pub original: PathBuf,
    pub stored: PathBuf,
}

pub fn expires_at(from_ms: i64, retention_days: u32) -> i64 {
    from_ms + i64::from(retention_days) * DAY_MS
}

/// Letra do drive para as mensagens: `D:`.
pub fn drive_label(dir: &Path) -> String {
    match dir.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => format!("{}:", char::from(letter).to_ascii_uppercase()),
            _ => prefix.as_os_str().to_string_lossy().into_owned(),
        },
        _ => dir.display().to_string(),
    }
}

/// Tamanho para as mensagens do backend: `512 MB`, `1,2 GB` (pt-BR) / `1.2 GB` (en).
pub fn size_text(bytes: u64) -> String {
    let gb = bytes as f64 / BYTES_PER_GB;
    if gb < 1.0 { format!("{} MB", (gb * 1024.0).ceil() as u64) } else { format!("{} GB", decimal(gb, 1)) }
}

/// Por que o destino não pode ser usado agora (o drive não existe ou o caminho não é absoluto).
pub fn unavailable_reason(dir: &Path) -> Option<String> {
    if !dir.is_absolute() {
        return Some(i18n::t_with("quarantine_op.not_absolute", &[("path", &dir.display())]));
    }
    let root = dir.ancestors().last().unwrap_or(dir);
    match fs::metadata(root) {
        Ok(_) => None,
        Err(_) => Some(i18n::t_with("quarantine_op.drive_unavailable", &[("drive", &drive_label(dir))])),
    }
}

/// Espaço livre no drive do destino, pelo Windows.
pub fn system_free_space(dir: &Path) -> Option<u64> {
    let root = dir.ancestors().last()?;
    disk::read_space(&root.to_string_lossy()).ok().map(|space| space.free_bytes)
}

/// Por que `needed` bytes não cabem no destino agora, sem criar nada (o modal do lote usa).
pub fn destination_problem(dir: &Path, needed: u64, free_space: &dyn Fn(&Path) -> Option<u64>) -> Option<String> {
    if let Some(reason) = unavailable_reason(dir) {
        return Some(reason);
    }
    match free_space(dir) {
        Some(free) if free < needed => Some(i18n::t_with(
            "quarantine_op.no_space",
            &[("drive", &drive_label(dir)), ("needed", &size_text(needed)), ("free", &size_text(free))],
        )),
        _ => None,
    }
}

/// Confere o destino e cria a pasta da quarentena antes de copiar um item (AC-29).
pub fn prepare_destination(dir: &Path, needed: u64, free_space: &dyn Fn(&Path) -> Option<u64>) -> Result<(), String> {
    if let Some(reason) = destination_problem(dir, needed, free_space) {
        return Err(reason);
    }
    fs::create_dir_all(dir)
        .map_err(|err| i18n::t_with("quarantine_op.create_failed", &[("drive", &drive_label(dir)), ("err", &err)]))
}

pub fn batch_dir(root: &Path, batch_id: &str) -> PathBuf {
    root.join(batch_id)
}

/// Pasta de um item no destino: `<raiz>\<lote>\<posição no lote>`.
pub fn item_dir(root: &Path, batch_id: &str, index: usize) -> PathBuf {
    batch_dir(root, batch_id).join(index.to_string())
}

/// Onde cada entrada mantida fica no destino: `<pasta do item>\<posição na varredura>\<nome>`. A
/// posição vem da lista completa da varredura, para a retomada achar a cópia sem a conferência.
pub fn stored_entries(item_dir: &Path, scanned: &[PathBuf], kept: &[PathBuf]) -> Vec<StoredEntry> {
    kept.iter()
        .enumerate()
        .map(|(fallback, entry)| {
            let position = scanned.iter().position(|e| e == entry).unwrap_or(fallback);
            let name = entry.file_name().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("item"));
            StoredEntry { original: entry.clone(), stored: item_dir.join(position.to_string()).join(name) }
        })
        .collect()
}

/// Junta as observações de um item numa linha.
pub fn join_notes(notes: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let parts: Vec<String> = notes.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// Um item da quarentena como a tela o mostra.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarantineItemView {
    pub id: String,
    pub batch_id: String,
    pub rule: String,
    pub path: String,
    pub label: Option<String>,
    pub root: String,
    pub size_bytes: u64,
    pub moved_at_ms: i64,
    pub expires_at_ms: i64,
    pub state: RecordState,
    pub note: Option<String>,
    pub conflicts: Vec<String>,
    /// O drive do destino deste item está acessível (restaurar e expirar funcionam).
    pub is_available: bool,
}

/// A tela Quarentena e o widget do Painel.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarantineView {
    /// Pasta das configurações atuais (lotes novos).
    pub dir: String,
    pub retention_days: u32,
    pub items: Vec<QuarantineItemView>,
    /// Drive inacessível (o da pasta atual ou o de algum item): restaurar e expirar ficam pausados.
    pub unavailable_drive: Option<String>,
    /// Por que restaurar e apagar estão desabilitados agora (lote em execução, RULE-15).
    pub blocked: Option<String>,
}

/// Monta a tela a partir do índice, com a disponibilidade de cada destino.
pub fn build_view(data_dir: &Path, dir: &Path, retention_days: u32, blocked: Option<String>) -> QuarantineView {
    let mut records: Vec<QuarantineRecord> = index::read(data_dir);
    records.sort_by(|a, b| b.moved_at_ms.cmp(&a.moved_at_ms).then_with(|| a.id.cmp(&b.id)));
    let mut availability: HashMap<PathBuf, bool> = HashMap::new();
    let mut is_available = |root: &Path| *availability.entry(root.to_path_buf()).or_insert_with(|| unavailable_reason(root).is_none());
    let mut unavailable_drive = (!is_available(dir)).then(|| drive_label(dir));
    let items = records
        .into_iter()
        .map(|record| {
            let available = is_available(&record.root) && crate::scan::walker::is_real_dir(&record.dir)
                && record.entries.iter().any(|entry| entry.stored.exists());
            if !available && unavailable_drive.is_none() {
                unavailable_drive = Some(drive_label(&record.root));
            }
            QuarantineItemView {
                id: record.id,
                batch_id: record.batch_id,
                rule: record.rule,
                path: record.path,
                label: record.label,
                root: record.root.display().to_string(),
                size_bytes: record.size_bytes,
                moved_at_ms: record.moved_at_ms,
                expires_at_ms: record.expires_at_ms,
                state: record.state,
                note: record.note,
                conflicts: record.conflicts,
                is_available: available,
            }
        })
        .collect();
    QuarantineView { dir: dir.display().to_string(), retention_days, items, unavailable_drive, blocked }
}
