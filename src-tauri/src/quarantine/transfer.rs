//! Mover um item para a quarentena (AC-28, RULE-06): copia cada arquivo para o destino, confere o
//! conteúdo byte a byte e só então apaga a origem. Se apagar a origem falhar no meio, devolve o que
//! já saiu a partir da cópia conferida; o que não voltar fica na quarentena, preso, sem expirar.
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use super::StoredEntry;
use super::restore::{self, Existing};
use crate::batch::actions::{self, Removal};
use crate::i18n;
use crate::scan::walker;

// Chaves dos motivos nos arquivos de idioma.
pub const LINK_INSIDE: &str = "quarantine_op.link_inside";
pub const COPY_MISMATCH: &str = "quarantine_op.copy_mismatch";

/// Motivo com o caminho: `{why}: {path}`.
fn at(key: &str, path: &Path) -> String {
    i18n::t_with("quarantine_op.at_path", &[("why", &i18n::t(key)), ("path", &path.display())])
}

fn io_at(key: &str, err: &io::Error, path: &Path) -> String {
    i18n::t_with(key, &[("err", err), ("path", &path.display())])
}

/// Copia um arquivo sem nunca sobrescrever o destino (substituído nos testes para simular falhas).
pub trait FileCopier {
    fn copy_new(&self, from: &Path, to: &Path) -> io::Result<u64>;
}

/// Cópia do Windows (`CopyFileW` com "falhar se existir"): mantém datas e atributos.
pub struct SystemCopier;

impl FileCopier for SystemCopier {
    #[cfg(windows)]
    fn copy_new(&self, from: &Path, to: &Path) -> io::Result<u64> {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CopyFileW(existing: *const u16, new: *const u16, fail_if_exists: i32) -> i32;
        }
        let (source, target) = (walker::verbatim_wide(from), walker::verbatim_wide(to));
        // SAFETY: os dois caminhos são UTF-16 terminados em NUL e vivem até o fim da chamada.
        if unsafe { CopyFileW(source.as_ptr(), target.as_ptr(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(fs::metadata(to)?.len())
    }

    #[cfg(not(windows))]
    fn copy_new(&self, from: &Path, to: &Path) -> io::Result<u64> {
        let mut source = File::open(from)?;
        let mut target = fs::OpenOptions::new().write(true).create_new(true).open(to)?;
        io::copy(&mut source, &mut target)
    }
}

/// Passo do item gravado no diário antes de ser executado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveStep {
    Copying,
    Verifying,
    DeletingSource,
}

/// O item na quarentena: as entradas copiadas e o tamanho guardado.
#[derive(Debug, Clone, PartialEq)]
pub struct MovedItem {
    pub entries: Vec<StoredEntry>,
    pub size_bytes: u64,
    pub note: Option<String>,
}

#[derive(Debug)]
pub enum MoveFailure {
    /// Nada saiu da origem; a cópia parcial foi removida.
    SourceIntact(String),
    /// Apagar a origem falhou no meio e tudo o que tinha saído voltou.
    RolledBack(String),
    /// Nem tudo voltou: a cópia fica na quarentena, presa (nunca expira).
    Held { reason: String, moved: MovedItem },
    /// O passo não pôde ser gravado no diário; nada fica pela metade e o lote para.
    Journal(String),
}

struct CopiedFile {
    source: PathBuf,
    stamp: walker::EntryStamp,
    len: u64,
    stored: PathBuf,
}

#[derive(Default)]
struct CopyPlan {
    files: Vec<CopiedFile>,
    /// Pastas da origem, cada uma antes das de dentro.
    dirs: Vec<PathBuf>,
}

/// Mesmo conteúdo, lido de novo dos dois lados.
pub fn same_content(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut left, mut right) = (File::open(a)?, File::open(b)?);
    if left.metadata()?.len() != right.metadata()?.len() {
        return Ok(false);
    }
    let (mut left_buf, mut right_buf) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    loop {
        let read = fill(&mut left, &mut left_buf)?;
        if read != fill(&mut right, &mut right_buf)? || left_buf[..read] != right_buf[..read] {
            return Ok(false);
        }
        if read == 0 {
            return Ok(true);
        }
    }
}

fn fill(file: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..])? {
            0 => break,
            read => filled += read,
        }
    }
    Ok(filled)
}

fn copy_tree(source: &Path, stored: &Path, copier: &dyn FileCopier, plan: &mut CopyPlan) -> Result<(), String> {
    let meta = match fs::symlink_metadata(source) {
        Ok(meta) => meta,
        Err(err) => return Err(io_at("quarantine_op.read_failed", &err, source)),
    };
    if walker::is_link(source) {
        return Err(at(LINK_INSIDE, source));
    }
    if meta.is_dir() {
        fs::create_dir_all(stored).map_err(|err| io_at("quarantine_op.create_dir_failed", &err, stored))?;
        plan.dirs.push(source.to_path_buf());
        let children = walker::read_dir(source).map_err(|err| io_at("quarantine_op.read_failed", &err, source))?;
        for child in children {
            let (child_source, child_stored) = (source.join(&child.name), stored.join(&child.name));
            if child.is_link() {
                return Err(at(LINK_INSIDE, &child_source));
            }
            copy_tree(&child_source, &child_stored, copier, plan)?;
        }
        return Ok(());
    }
    if let Some(parent) = stored.parent() {
        fs::create_dir_all(parent).map_err(|err| io_at("quarantine_op.create_dir_failed", &err, parent))?;
    }
    let stamp = walker::entry_stamp(source).ok_or_else(|| at("batch_exec.skip.unreadable", source))?;
    let len = copier
        .copy_new(source, stored)
        .map_err(|err| io_at("quarantine_op.copy_failed", &err, source))?;
    plan.files.push(CopiedFile { stamp, source: source.to_path_buf(), len, stored: stored.to_path_buf() });
    Ok(())
}

/// Apaga a cópia de um item (parcial ou inteira); devolve o motivo se algo ficou.
pub fn discard_copy(item_dir: &Path) -> Option<String> {
    actions::remove_entries(&[item_dir.to_path_buf()]).reason()
}

fn source_intact(item_dir: &Path, reason: String) -> MoveFailure {
    match discard_copy(item_dir) {
        None => MoveFailure::SourceIntact(reason),
        Some(left) => MoveFailure::SourceIntact(i18n::t_with("quarantine_op.partial_copy_left", &[("reason", &reason), ("left", &left)])),
    }
}

/// Bytes guardados no destino para estas entradas.
pub fn stored_size(entries: &[StoredEntry]) -> u64 {
    fn walk(path: &Path) -> u64 {
        let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
        if !meta.is_dir() {
            return meta.len();
        }
        walker::read_dir(path).unwrap_or_default().iter().map(|child| walk(&path.join(&child.name))).sum()
    }
    entries.iter().map(|entry| walk(&entry.stored)).sum()
}

/// Devolve à origem o que saiu, a partir da cópia conferida, e apaga a cópia do item. `Err` quando
/// nem tudo voltou: a cópia fica no destino.
pub fn roll_back(entries: &[StoredEntry], item_dir: &Path, copier: &dyn FileCopier) -> Result<(), String> {
    if let Some(reason) = super::unavailable_reason(item_dir) {
        return Err(reason);
    }
    let result = restore::restore_entries(entries, copier, Existing::DropIfSame);
    if result.failures.is_empty() && result.conflicts.is_empty() {
        return match discard_copy(item_dir) {
            None => Ok(()),
            Some(left) => Err(i18n::t_with("quarantine_op.copy_not_removed", &[("left", &left)])),
        };
    }
    let left = result.failures.len() + result.conflicts.len();
    let first = result
        .failures
        .first()
        .map(|(path, why)| i18n::t_with("quarantine_op.at_path", &[("why", why), ("path", &path.display())]))
        .or_else(|| result.conflicts.first().map(|path| at("quarantine_op.source_changed", path)))
        .unwrap_or_default();
    Err(i18n::t_with("quarantine_op.files_not_back", &[("left", &left), ("first", &first)]))
}

/// Copia, confere e apaga a origem das entradas, gravando cada passo com `step` antes de executá-lo.
pub fn move_entries(
    entries: &[StoredEntry],
    item_dir: &Path,
    copier: &dyn FileCopier,
    step: &mut dyn FnMut(MoveStep) -> Result<(), String>,
) -> Result<MovedItem, MoveFailure> {
    step(MoveStep::Copying).map_err(MoveFailure::Journal)?;
    if item_dir.exists() {
        return Err(MoveFailure::SourceIntact(at("quarantine_op.target_exists", item_dir)));
    }
    let mut plan = CopyPlan::default();
    for entry in entries {
        if let Err(reason) = copy_tree(&entry.original, &entry.stored, copier, &mut plan) {
            return Err(source_intact(item_dir, reason));
        }
    }

    if let Err(reason) = step(MoveStep::Verifying) {
        let _ = discard_copy(item_dir);
        return Err(MoveFailure::Journal(reason));
    }
    for file in &plan.files {
        match same_content(&file.source, &file.stored) {
            Ok(true) => {}
            Ok(false) => return Err(source_intact(item_dir, at(COPY_MISMATCH, &file.source))),
            Err(err) => return Err(source_intact(item_dir, io_at("quarantine_op.verify_failed", &err, &file.source))),
        }
    }

    if let Err(reason) = step(MoveStep::DeletingSource) {
        let _ = discard_copy(item_dir);
        return Err(MoveFailure::Journal(reason));
    }
    let size_bytes = plan.files.iter().map(|file| file.len).sum();
    for file in &plan.files {
        let mut removal = Removal::default();
        if walker::entry_stamp(&file.source) != Some(file.stamp)
            || !file.source.ancestors().skip(1).all(walker::is_real_dir)
            || !same_content(&file.source, &file.stored).unwrap_or(false)
        {
            removal.failures.push((file.source.clone(), i18n::t(COPY_MISMATCH)));
        } else {
            actions::remove_entry(&file.source, &mut removal);
        }
        if let Some(reason) = removal.reason() {
            let reason = i18n::t_with("quarantine_op.source_delete_failed", &[("reason", &reason)]);
            return Err(match roll_back(entries, item_dir, copier) {
                Ok(()) => MoveFailure::RolledBack(i18n::t_with("quarantine_op.rolled_back", &[("reason", &reason)])),
                Err(left) => MoveFailure::Held {
                    reason: i18n::t_with("quarantine_op.held", &[("reason", &reason), ("left", &left)]),
                    moved: MovedItem { entries: entries.to_vec(), size_bytes: stored_size(entries), note: None },
                },
            });
        }
    }
    // Pastas da origem, das mais fundas para as mais rasas; uma que ganhou arquivo novo fica.
    let kept_dirs = plan.dirs.iter().rev().filter(|dir| fs::remove_dir(dir).is_err() && dir.exists()).count();
    let note = (kept_dirs > 0).then(|| i18n::t_with("quarantine_op.dirs_kept", &[("count", &kept_dirs)]));
    Ok(MovedItem { entries: entries.to_vec(), size_bytes, note })
}
