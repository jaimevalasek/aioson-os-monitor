//! Restaurar da quarentena (AC-35): cada arquivo volta ao caminho original (copia, confere, apaga
//! da quarentena); o que já existe no caminho original nunca é sobrescrito e fica como conflito.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::index::{self, QuarantineRecord};
use super::transfer::{self, FileCopier};
use super::{StoredEntry, unavailable_reason};
use crate::batch::actions::{self, Removal};
use crate::history::{self, QuarantineEventKind};
use crate::i18n;
use crate::scan::walker;

/// Chave do erro de item que saiu da quarentena.
pub const NOT_IN_QUARANTINE: &str = "quarantine_op.not_in_quarantine";

/// O que fazer com um arquivo que já existe no caminho original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Existing {
    /// Restaurar pelo usuário: não sobrescreve e mostra o conflito.
    Conflict,
    /// Devolver o que saiu no meio de uma transferência: o arquivo igual nunca saiu e a cópia é descartada.
    DropIfSame,
}

#[derive(Debug, Default)]
pub struct RestoreResult {
    pub restored_files: u64,
    pub restored_bytes: u64,
    /// Caminhos originais que já existiam (a cópia ficou na quarentena).
    pub conflicts: Vec<PathBuf>,
    pub failures: Vec<(PathBuf, String)>,
}

fn remove_stored(path: &Path) -> Option<String> {
    let mut removal = Removal::default();
    actions::remove_entry(path, &mut removal);
    removal.reason()
}

fn restore_file(stored: &Path, original: &Path, copier: &dyn FileCopier, existing: Existing, result: &mut RestoreResult) {
    if fs::symlink_metadata(original).is_ok() {
        let is_same = existing == Existing::DropIfSame && transfer::same_content(stored, original).unwrap_or(false);
        match is_same.then(|| remove_stored(stored)) {
            Some(None) => {}
            Some(Some(reason)) => result.failures.push((stored.to_path_buf(), reason)),
            None => result.conflicts.push(original.to_path_buf()),
        }
        return;
    }
    if let Some(parent) = original.parent()
        && let Err(err) = fs::create_dir_all(parent)
    {
        result.failures.push((original.to_path_buf(), i18n::t_with("quarantine_op.restore.create_dir", &[("err", &err)])));
        return;
    }
    let len = match copier.copy_new(stored, original) {
        Ok(len) => len,
        // Apareceu entre a conferência e a cópia: nada foi sobrescrito.
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            result.conflicts.push(original.to_path_buf());
            return;
        }
        Err(err) => {
            let _ = remove_stored(original);
            result.failures.push((original.to_path_buf(), i18n::t_with("quarantine_op.restore.copy", &[("err", &err)])));
            return;
        }
    };
    if !transfer::same_content(stored, original).unwrap_or(false) {
        // O arquivo criado agora não confere: sai, e a cópia da quarentena continua lá.
        let _ = remove_stored(original);
        result.failures.push((original.to_path_buf(), i18n::t("quarantine_op.restore.mismatch")));
        return;
    }
    result.restored_files += 1;
    result.restored_bytes += len;
    if let Some(reason) = remove_stored(stored) {
        result.failures.push((stored.to_path_buf(), i18n::t_with("quarantine_op.restore.copy_left", &[("reason", &reason)])));
    }
}

fn restore_path(stored: &Path, original: &Path, copier: &dyn FileCopier, existing: Existing, result: &mut RestoreResult) {
    let meta = match fs::symlink_metadata(stored) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return,
        Err(err) => {
            result.failures.push((stored.to_path_buf(), i18n::t_with("quarantine_op.restore.read_copy", &[("err", &err)])));
            return;
        }
    };
    if !meta.is_dir() {
        restore_file(stored, original, copier, existing, result);
        return;
    }
    if let Err(err) = fs::create_dir_all(original) {
        result.failures.push((original.to_path_buf(), i18n::t_with("quarantine_op.restore.create_dir", &[("err", &err)])));
        return;
    }
    match walker::read_dir(stored) {
        Ok(children) => {
            for child in children {
                restore_path(&stored.join(&child.name), &original.join(&child.name), copier, existing, result);
            }
        }
        Err(err) => result.failures.push((stored.to_path_buf(), i18n::t_with("quarantine_op.restore.read_copy", &[("err", &err)]))),
    }
    // A pasta da cópia sai quando tudo dentro dela voltou.
    let _ = fs::remove_dir(stored);
}

/// Devolve as entradas ao caminho original, arquivo a arquivo.
pub fn restore_entries(entries: &[StoredEntry], copier: &dyn FileCopier, existing: Existing) -> RestoreResult {
    let mut result = RestoreResult::default();
    for entry in entries {
        restore_path(&entry.stored, &entry.original, copier, existing, &mut result);
    }
    result
}

/// Resultado de "Restaurar" para a tela.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    pub path: String,
    pub restored_files: u64,
    pub restored_bytes: u64,
    pub conflicts: Vec<String>,
    pub failures: Vec<String>,
    /// O item saiu da quarentena (nada ficou para trás).
    pub is_complete: bool,
}

fn is_dir_empty(dir: &Path) -> bool {
    walker::read_dir(dir).map(|children| children.is_empty()).unwrap_or(false)
}

/// Tira do destino as pastas vazias do item (as de cada entrada e a do item).
fn prune_empty(record: &QuarantineRecord) {
    for entry in &record.entries {
        if let Some(parent) = entry.stored.parent()
            && is_dir_empty(parent)
        {
            let _ = fs::remove_dir(parent);
        }
    }
    if is_dir_empty(&record.dir) {
        let _ = fs::remove_dir(&record.dir);
    }
}

/// "Restaurar" confirmado no modal: devolve o item e atualiza o índice, o manifesto e o Histórico.
pub fn restore_record(data_dir: &Path, id: &str, copier: &dyn FileCopier, now_ms: i64) -> Result<RestoreReport, String> {
    let record = index::find(data_dir, id).ok_or_else(|| i18n::t(NOT_IN_QUARANTINE))?;
    if let Some(reason) = unavailable_reason(&record.root) {
        return Err(i18n::t_with("quarantine_op.restore_paused", &[("reason", &reason)]));
    }
    if !walker::is_real_dir(&record.dir) || !record.entries.iter().any(|entry| entry.stored.exists()) {
        return Err(i18n::t("batch_exec.skip.unreadable"));
    }
    let result = restore_entries(&record.entries, copier, Existing::Conflict);
    prune_empty(&record);
    if let Some(reason) = unavailable_reason(&record.root) {
        return Err(i18n::t_with("quarantine_op.restore_paused", &[("reason", &reason)]));
    }
    let is_complete = result.failures.is_empty() && result.conflicts.is_empty()
        && matches!(record.dir.try_exists(), Ok(false));
    let conflicts: Vec<String> = result.conflicts.iter().map(|p| p.display().to_string()).collect();
    let remaining = transfer::stored_size(&record.entries);
    let saved = index::update(data_dir, |records| {
        if is_complete {
            records.retain(|r| r.id != record.id);
        } else if let Some(kept) = records.iter_mut().find(|r| r.id == record.id) {
            kept.conflicts.clone_from(&conflicts);
            kept.size_bytes = remaining;
        }
    });
    if let Err(err) = saved {
        return Err(i18n::t_with("quarantine_op.restore_index_write", &[("err", &err)]));
    }
    let kind = if is_complete { QuarantineEventKind::Restored } else { QuarantineEventKind::PartlyRestored };
    history::record_quarantine(data_dir, &history::QuarantineEvent::new(now_ms, kind, &record, result.restored_bytes, conflicts.len()));
    Ok(RestoreReport {
        path: record.path,
        restored_files: result.restored_files,
        restored_bytes: result.restored_bytes,
        conflicts,
        failures: result.failures.iter().map(|(path, why)| format!("{why}: {}", path.display())).collect(),
        is_complete,
    })
}
