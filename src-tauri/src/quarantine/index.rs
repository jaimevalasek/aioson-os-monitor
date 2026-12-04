//! Índice da quarentena na pasta de dados (`%APPDATA%`): origem, destino e expiração de cada item,
//! fixados na confirmação do lote (RULE-16). Cada lote também deixa um `manifest.json` na pasta dele
//! no destino: reinstalar o app (pasta de dados nova) retoma os itens a partir dos manifestos.
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use super::transfer::MovedItem;
use super::{QuarantinePlan, StoredEntry, batch_dir};
use crate::batch::BatchItem;

pub const INDEX_FILE: &str = "quarantine-index.json";
pub const MANIFEST_FILE: &str = "manifest.json";
const INDEX_VERSION: u32 = 1;

/// Leituras e gravações do índice, uma por vez no processo.
static INDEX_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecordState {
    /// Restaurável até a expiração.
    Active,
    /// A transferência falhou no meio e nem tudo voltou à origem: nunca expira (RULE-06).
    Held,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarantineRecord {
    pub id: String,
    pub batch_id: String,
    pub rule: String,
    /// Caminho do item como a Revisão mostrou.
    pub path: String,
    pub label: Option<String>,
    /// Pasta da quarentena fixada na confirmação do lote.
    pub root: PathBuf,
    /// Pasta deste item no destino.
    pub dir: PathBuf,
    pub entries: Vec<StoredEntry>,
    pub size_bytes: u64,
    pub moved_at_ms: i64,
    pub expires_at_ms: i64,
    pub state: RecordState,
    #[serde(default)]
    pub note: Option<String>,
    /// Caminhos originais que já existiam quando o item foi restaurado.
    #[serde(default)]
    pub conflicts: Vec<String>,
}

impl QuarantineRecord {
    pub fn new(batch_id: &str, index: usize, item: &BatchItem, plan: &QuarantinePlan, moved: MovedItem, now_ms: i64, state: RecordState) -> Self {
        Self {
            id: format!("{batch_id}-{index}"),
            batch_id: batch_id.to_string(),
            rule: item.rule.clone(),
            path: item.path.clone(),
            label: item.label.clone(),
            root: plan.dir.clone(),
            dir: super::item_dir(&plan.dir, batch_id, index),
            entries: moved.entries,
            size_bytes: moved.size_bytes,
            moved_at_ms: now_ms,
            expires_at_ms: plan.expires_at_ms,
            state,
            note: moved.note,
            conflicts: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexFile {
    version: u32,
    records: Vec<QuarantineRecord>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    version: u32,
    batch_id: String,
    records: Vec<QuarantineRecord>,
}

pub fn index_path(data_dir: &Path) -> PathBuf {
    data_dir.join(INDEX_FILE)
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    INDEX_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Lê o arquivo; um índice ilegível é guardado como `.bak` e os manifestos do destino o refazem.
fn read_file(data_dir: &Path) -> Vec<QuarantineRecord> {
    let path = index_path(data_dir);
    let Ok(text) = fs::read_to_string(&path) else { return Vec::new() };
    match serde_json::from_str::<IndexFile>(&text) {
        Ok(file) => file.records,
        Err(_) => {
            let _ = fs::copy(&path, data_dir.join(format!("{INDEX_FILE}.bak")));
            Vec::new()
        }
    }
}

/// Grava um JSON por arquivo temporário + troca, para nunca deixar um arquivo pela metade.
fn write_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, serde_json::to_string_pretty(value).map_err(io::Error::other)?)?;
    fs::rename(&temp, path)
}

pub fn read(data_dir: &Path) -> Vec<QuarantineRecord> {
    let _guard = lock();
    read_file(data_dir)
}

pub fn find(data_dir: &Path, id: &str) -> Option<QuarantineRecord> {
    read(data_dir).into_iter().find(|record| record.id == id)
}

/// Reescreve o manifesto de um lote no destino (ou o apaga com a pasta, quando o lote saiu todo).
/// O destino pode estar indisponível: o índice continua valendo e o manifesto é refeito na próxima mudança.
fn sync_manifest(records: &[QuarantineRecord], root: &Path, batch_id: &str) {
    let dir = batch_dir(root, batch_id);
    let list: Vec<QuarantineRecord> = records.iter().filter(|r| r.root == root && r.batch_id == batch_id).cloned().collect();
    if list.is_empty() {
        let _ = fs::remove_file(dir.join(MANIFEST_FILE));
        let _ = fs::remove_dir(&dir);
    } else if dir.is_dir() {
        let _ = write_json(&dir.join(MANIFEST_FILE), &Manifest { version: INDEX_VERSION, batch_id: batch_id.to_string(), records: list });
    }
}

/// Aplica `change` ao índice e grava; os manifestos dos lotes que mudaram acompanham.
pub fn update<R>(data_dir: &Path, change: impl FnOnce(&mut Vec<QuarantineRecord>) -> R) -> io::Result<R> {
    let _guard = lock();
    let before = read_file(data_dir);
    let mut records = before.clone();
    let result = change(&mut records);
    write_json(&index_path(data_dir), &IndexFile { version: INDEX_VERSION, records: records.clone() })?;
    let touched: BTreeSet<(PathBuf, String)> = before
        .iter()
        .filter(|old| !records.contains(old))
        .chain(records.iter().filter(|new| !before.contains(new)))
        .map(|r| (r.root.clone(), r.batch_id.clone()))
        .collect();
    for (root, batch_id) in touched {
        sync_manifest(&records, &root, &batch_id);
    }
    Ok(result)
}

pub fn add(data_dir: &Path, record: QuarantineRecord) -> io::Result<()> {
    update(data_dir, |records| {
        records.retain(|r| r.id != record.id);
        records.push(record);
    })
}

/// Reinstalação: os itens que os manifestos de `root` guardam e o índice não conhece voltam ao índice.
pub fn import_manifests(data_dir: &Path, root: &Path) -> io::Result<usize> {
    let Ok(batches) = fs::read_dir(root) else { return Ok(0) };
    let mut found: Vec<QuarantineRecord> = Vec::new();
    for batch in batches.flatten() {
        let Ok(text) = fs::read_to_string(batch.path().join(MANIFEST_FILE)) else { continue };
        if let Ok(manifest) = serde_json::from_str::<Manifest>(&text) {
            found.extend(manifest.records.into_iter().filter(|r| r.dir.is_dir()));
        }
    }
    if found.is_empty() {
        return Ok(0);
    }
    update(data_dir, |records| {
        let before = records.len();
        for record in found {
            if !records.iter().any(|r| r.id == record.id) {
                records.push(record);
            }
        }
        records.len() - before
    })
}
