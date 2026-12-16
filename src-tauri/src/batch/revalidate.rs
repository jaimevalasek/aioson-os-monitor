//! Conferência de cada item imediatamente antes de agir (RULE-05, AC-26): o item existe, a regra
//! ainda casa, nada nele ficou protegido, o projeto não passou de inativo para ativo e nada mudou
//! desde a varredura. Só as entradas da varredura são consideradas; uma entrada nova nunca entra.
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::BatchItem;
use crate::i18n;
use crate::scan::catalog::{self, DirFacts};
use crate::scan::project::{self, DAY_MS};
use crate::scan::protect::{self, Protector};
use crate::scan::walker::{self, DirEntry};

// Chaves dos motivos de pulo nos arquivos de idioma.
pub const SKIP_ACTIVE: &str = "batch_exec.skip.active";
pub const SKIP_CHANGED: &str = "batch_exec.skip.changed";
pub const SKIP_GONE: &str = "batch_exec.skip.gone";
pub const SKIP_RULE: &str = "batch_exec.skip.rule";
pub const SKIP_PROTECTED: &str = "batch_exec.skip.protected";

pub struct RevalidationContext<'a> {
    pub protector: &'a Protector,
    /// Caminhos protegidos do usuário no momento da execução.
    pub user_paths: &'a [String],
    pub scan_started_at_ms: i64,
    pub now_ms: i64,
    pub active_project_days: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Revalidation {
    /// Segue com estas entradas; `note` diz quantas ficaram no lugar (mudaram ou ficaram protegidas).
    Proceed { entries: Vec<PathBuf>, note: Option<String> },
    Skip(String),
}

enum EntryState {
    Unchanged,
    Gone,
    Changed,
    Protected(String),
    Unavailable(String),
}

fn real_parents(path: &Path) -> bool {
    path.ancestors().skip(1).all(walker::is_real_dir)
}

fn inspect_original(item: &BatchItem, index: usize, ctx: &RevalidationContext<'_>, resuming: bool) -> EntryState {
    let path = &item.entries[index];
    if !real_parents(path) {
        return EntryState::Unavailable(i18n::t("batch_exec.skip.unreadable"));
    }
    let Some(stamp) = walker::entry_stamp(path) else {
        return if matches!(path.try_exists(), Ok(false)) { EntryState::Gone }
            else { EntryState::Unavailable(i18n::t("batch_exec.skip.unreadable")) };
    };
    let Some(Some(original)) = item.entry_stamps.get(index) else {
        return EntryState::Unavailable(i18n::t("batch_exec.skip.unreadable"));
    };
    // Deleting a child changes directory timestamps, but never changes the directory ID.
    if *original != stamp && !(resuming && path.is_dir() && original[..3] == stamp[..3]) {
        return EntryState::Changed;
    }
    let cutoff = item.older_than_days.map_or(ctx.scan_started_at_ms, |days| {
        ctx.scan_started_at_ms.min(ctx.now_ms - i64::from(days) * DAY_MS - 1)
    });
    inspect(path, ctx.protector, cutoff, resuming)
}

pub(super) fn still_identical(item: &BatchItem, eligible: &[PathBuf]) -> bool {
    let mut originals = item.entries.iter().zip(&item.entry_stamps);
    eligible.iter().all(|path| {
        let Some((_, Some(stamp))) = originals.find(|(entry, _)| *entry == path) else { return false };
        real_parents(path) && walker::entry_stamp(path).as_ref() == Some(stamp)
    })
}

pub fn revalidate(item: &BatchItem, ctx: &RevalidationContext<'_>) -> Revalidation {
    check(item, ctx, false)
}

pub(super) fn check(item: &BatchItem, ctx: &RevalidationContext<'_>, resuming: bool) -> Revalidation {
    let item_path = Path::new(&item.path);
    if item.entries.len() == 1 && protect::user_protection(item_path, ctx.user_paths).is_some() {
        return Revalidation::Skip(i18n::t(SKIP_PROTECTED));
    }
    if !real_parents(item_path) || !rule_still_matches(item, ctx) {
        return Revalidation::Skip(i18n::t(SKIP_RULE));
    }
    if let Some(root) = &item.project_root {
        match project_is_active(Path::new(root), ctx, item.was_active) {
            Err(_) => return Revalidation::Skip(i18n::t("batch_exec.skip.unreadable")),
            Ok(true) => return Revalidation::Skip(i18n::t(SKIP_ACTIVE)),
            Ok(false) => {}
        }
    }
    let still_old = old_versions(item);
    let (mut changed, mut protected, mut unavailable) = (0usize, None::<String>, None::<String>);
    let mut entries = Vec::new();
    for (index, entry) in item.entries.iter().enumerate() {
        let state = if still_old.as_ref().is_some_and(|old| !old.contains(entry)) {
            EntryState::Changed
        } else if let Some(reason) = protect::user_protection(entry, ctx.user_paths) {
            EntryState::Protected(reason)
        } else {
            inspect_original(item, index, ctx, resuming)
        };
        match state {
            EntryState::Unchanged => entries.push(entry.clone()),
            EntryState::Gone => {}
            EntryState::Unavailable(reason) => { unavailable.get_or_insert(reason); }
            EntryState::Changed => changed += 1,
            EntryState::Protected(reason) => {
                protected.get_or_insert(reason);
            }
        }
    }
    let left = item.entries.len() - entries.len();
    if entries.is_empty() || (item.action == super::ItemAction::Command && left > 0) {
        if let Some(reason) = unavailable { return Revalidation::Skip(reason); }
        let reason = match protected {
            Some(why) => i18n::t_with("batch_exec.skip.protected_why", &[("why", &why)]),
            None if changed > 0 => i18n::t(SKIP_CHANGED),
            None => i18n::t(SKIP_GONE),
        };
        return Revalidation::Skip(reason);
    }
    let note = (left > 0).then(|| {
        let counts = i18n::t_with("batch_exec.note.entries_left", &[("left", &left), ("total", &item.entries.len())]);
        let reason = unavailable.or(protected).unwrap_or_else(|| i18n::t(if changed > 0 { SKIP_CHANGED } else { SKIP_GONE }));
        format!("{counts} · {reason}")
    });
    Revalidation::Proceed { entries, note }
}

/// A regra de projeto ainda casa com a pasta; os locais do catálogo continuam pastas reais.
fn rule_still_matches(item: &BatchItem, ctx: &RevalidationContext<'_>) -> bool {
    let path = Path::new(&item.path);
    if crate::scan::residues::is_residue(&item.rule) {
        return item.action == super::ItemAction::Quarantine && item.residue_evidence.as_ref().is_some_and(|proof| {
            proof.matches(&item.rule, path, &item.entries, item.estimated_bytes, ctx.now_ms, ctx.active_project_days)
        });
    }
    match item.rule.as_str() {
        catalog::CARGO_TARGET | catalog::NODE_MODULES | catalog::BUILD_OUTPUTS | catalog::STRAY_PATH_DIRS => {
            if item.rule == catalog::STRAY_PATH_DIRS && !item.project_root.as_ref().is_some_and(|root| {
                walker::read_dir(Path::new(root)).is_ok_and(|entries| DirFacts::from_entries(&entries).is_project_root())
            }) {
                return false;
            }
            project_rule_matches(path, &item.rule)
        }
        catalog::RUSTUP_OLD_TOOLCHAINS => {
            let Some(home) = path.parent().and_then(Path::parent) else { return false };
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else { return false };
            crate::scan::locations::rustup_channels(home).is_some_and(|channels| {
                !catalog::toolchain_is_referenced(name, &channels)
            }) && walker::is_real_dir(path)
        }
        _ => walker::is_real_dir(path),
    }
}

fn project_rule_matches(path: &Path, rule: &str) -> bool {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { return false };
    let Ok(entries) = walker::read_dir(parent) else { return false };
    let Some(entry) = entries.iter().find(|e| e.name == name) else { return false };
    if entry.is_link() || !entry.is_dir() {
        return false;
    }
    let facts = DirFacts::from_entries(&entries);
    catalog::match_project_dir(parent, entry, &facts, true) == Some(rule)
}

/// Versões do Playwright que ainda são antigas (uma mais nova da mesma família continua lá).
fn old_versions(item: &BatchItem) -> Option<Vec<PathBuf>> {
    use crate::scan::catalog_extended::{VSCODE_EXTENSION_OLD_VERSIONS, extension_old_versions, extensions_in_use};
    if !matches!(item.rule.as_str(), catalog::PLAYWRIGHT_BROWSERS | VSCODE_EXTENSION_OLD_VERSIONS) {
        return None;
    }
    let dir = Path::new(&item.path);
    let names: Vec<String> = walker::read_dir(dir)
        .unwrap_or_default()
        .iter()
        .filter(|e| e.is_dir() && !e.is_link())
        .filter_map(|e| e.name_str().map(str::to_string))
        .collect();
    let old = if item.rule == VSCODE_EXTENSION_OLD_VERSIONS {
        let Ok(active) = extensions_in_use(dir) else { return Some(Vec::new()) };
        extension_old_versions(&names, &active)
    } else {
        catalog::playwright_old_versions(&names)
    };
    Some(old.into_iter().map(|name| dir.join(name)).collect())
}

/// RULE-03 na hora de agir: commit ou arquivo modificado nos últimos N dias. Como na varredura, o
/// git só é consultado quando o projeto tem repositório próprio: sem `.git`, o `git log` subiria
/// até um repositório de fora e traria a data de commit de outro projeto.
fn project_is_active(root: &Path, ctx: &RevalidationContext<'_>, was_active: bool) -> std::io::Result<bool> {
    let cutoff = if was_active { ctx.scan_started_at_ms.saturating_add(1) }
        else { ctx.now_ms - i64::from(ctx.active_project_days) * DAY_MS };
    if root.join(".git").try_exists()? && project::last_commit_ms(root).is_some_and(|time| time >= cutoff) {
        return Ok(true);
    }
    has_recent_change(root, cutoff)
}

/// Algum arquivo do projeto mudou depois do corte, com o mesmo recorte da varredura: fora das
/// pastas candidatas, de `.git`, de `node_modules`, das pastas de extensão e de links.
fn has_recent_change(root: &Path, cutoff_ms: i64) -> std::io::Result<bool> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = walker::read_dir(&dir)?;
        let facts = DirFacts::from_entries(&entries);
        for entry in &entries {
            if entry.is_link() {
                continue;
            }
            if !entry.is_dir() {
                if entry.modified_ms >= cutoff_ms {
                    return Ok(true);
                }
                continue;
            }
            let name = entry.name_str().unwrap_or_default();
            if entry.name_is(".git") || entry.name_is("node_modules") || catalog::is_extension_dir(&dir, name) {
                continue;
            }
            if catalog::match_project_dir(&dir, entry, &facts, true).is_some() {
                continue;
            }
            stack.push(dir.join(&entry.name));
        }
    }
    Ok(false)
}

fn modified_ms(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(i64::MAX)
}

#[cfg(windows)]
fn entry_attributes(meta: &fs::Metadata) -> u32 {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes()
}

#[cfg(not(windows))]
fn entry_attributes(meta: &fs::Metadata) -> u32 {
    if meta.is_dir() { 0x10 } else { 0 }
}

fn file_access(path: &Path) -> EntryState {
    let mut options = fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0);
    }
    match options.read(true).open(path) {
        Ok(_) => EntryState::Unchanged,
        Err(err) => {
            let key = match err.raw_os_error() {
                Some(32 | 33) => "batch_exec.error.file_in_use",
                _ => "batch_exec.skip.unreadable",
            };
            EntryState::Unavailable(format!("{}: {}", i18n::t(key), path.display()))
        }
    }
}

fn inspect(path: &Path, protector: &Protector, cutoff: i64, resuming: bool) -> EntryState {
    let is_newer = |entry: &DirEntry| entry.modified_ms > cutoff && !(resuming && entry.is_dir());
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return EntryState::Gone,
        Err(_) => return EntryState::Unavailable(i18n::t("batch_exec.skip.unreadable")),
    };
    let entry = DirEntry {
        name: path.file_name().map(|n| n.to_os_string()).unwrap_or_default(),
        attributes: entry_attributes(&meta),
        size: meta.len(),
        modified_ms: modified_ms(&meta),
        file_id: 0,
    };
    // A varredura nunca lista um link como entrada: se virou link, não é mais o mesmo item.
    if entry.is_link() || is_newer(&entry) {
        return EntryState::Changed;
    }
    if let Some(reason) = protector.probe_reason(path, &entry) {
        return EntryState::Protected(i18n::t(reason));
    }
    if !entry.is_dir() {
        return file_access(path);
    }
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(children) = walker::read_dir(&dir) else {
            return EntryState::Unavailable(i18n::t("batch_exec.skip.unreadable"));
        };
        for child in &children {
            let child_path = dir.join(&child.name);
            if let Some(reason) = protector.probe_reason(&child_path, child) {
                return EntryState::Protected(i18n::t(reason));
            }
            if is_newer(child) {
                return EntryState::Changed;
            }
            if child.is_dir() && !child.is_link() {
                stack.push(child_path);
            } else if !child.is_link() {
                let state = file_access(&child_path);
                if !matches!(state, EntryState::Unchanged) { return state; }
            }
        }
    }
    EntryState::Unchanged
}
