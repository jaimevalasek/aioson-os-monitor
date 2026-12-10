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
}

pub fn revalidate(item: &BatchItem, ctx: &RevalidationContext<'_>) -> Revalidation {
    let item_path = Path::new(&item.path);
    if protect::user_protection(item_path, ctx.user_paths).is_some() {
        return Revalidation::Skip(i18n::t(SKIP_PROTECTED));
    }
    if !rule_still_matches(item) {
        return Revalidation::Skip(i18n::t(SKIP_RULE));
    }
    if !item.was_active
        && let Some(root) = &item.project_root
        && project_is_active(Path::new(root), ctx)
    {
        return Revalidation::Skip(i18n::t(SKIP_ACTIVE));
    }
    let still_old = playwright_old_entries(item);
    let (mut changed, mut protected_count, mut protected) = (0usize, 0usize, None::<String>);
    let mut entries = Vec::new();
    for entry in &item.entries {
        let state = if still_old.as_ref().is_some_and(|old| !old.contains(entry)) {
            EntryState::Changed
        } else if let Some(reason) = protect::user_protection(entry, ctx.user_paths) {
            EntryState::Protected(reason)
        } else {
            check_entry(entry, ctx)
        };
        match state {
            EntryState::Unchanged => entries.push(entry.clone()),
            EntryState::Gone => {}
            EntryState::Changed => changed += 1,
            EntryState::Protected(reason) => {
                protected_count += 1;
                protected.get_or_insert(reason);
            }
        }
    }
    if entries.is_empty() {
        let reason = match protected {
            Some(why) => i18n::t_with("batch_exec.skip.protected_why", &[("why", &why)]),
            None if changed > 0 => i18n::t(SKIP_CHANGED),
            None => i18n::t(SKIP_GONE),
        };
        return Revalidation::Skip(reason);
    }
    let left = changed + protected_count;
    let note = (left > 0).then(|| {
        i18n::t_with("batch_exec.note.entries_left", &[("left", &left), ("total", &item.entries.len())])
    });
    Revalidation::Proceed { entries, note }
}

/// A regra de projeto ainda casa com a pasta; os locais do catálogo continuam pastas reais.
fn rule_still_matches(item: &BatchItem) -> bool {
    let path = Path::new(&item.path);
    match item.rule.as_str() {
        catalog::CARGO_TARGET | catalog::NODE_MODULES | catalog::BUILD_OUTPUTS | catalog::STRAY_PATH_DIRS => {
            project_rule_matches(path, &item.rule)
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
fn playwright_old_entries(item: &BatchItem) -> Option<Vec<PathBuf>> {
    if item.rule != catalog::PLAYWRIGHT_BROWSERS {
        return None;
    }
    let dir = Path::new(&item.path);
    let names: Vec<String> = walker::read_dir(dir)
        .unwrap_or_default()
        .iter()
        .filter(|e| e.is_dir() && !e.is_link())
        .filter_map(|e| e.name_str().map(str::to_string))
        .collect();
    Some(catalog::playwright_old_versions(&names).into_iter().map(|name| dir.join(name)).collect())
}

/// RULE-03 na hora de agir: commit ou arquivo modificado nos últimos N dias. Como na varredura, o
/// git só é consultado quando o projeto tem repositório próprio: sem `.git`, o `git log` subiria
/// até um repositório de fora e traria a data de commit de outro projeto.
fn project_is_active(root: &Path, ctx: &RevalidationContext<'_>) -> bool {
    let has_own_repo = root.join(".git").exists();
    if has_own_repo && project::is_recent(project::last_commit_ms(root), ctx.now_ms, ctx.active_project_days) {
        return true;
    }
    has_recent_change(root, ctx.now_ms - i64::from(ctx.active_project_days) * DAY_MS)
}

/// Algum arquivo do projeto mudou depois do corte, com o mesmo recorte da varredura: fora das
/// pastas candidatas, de `.git`, de `node_modules`, das pastas de extensão e de links.
fn has_recent_change(root: &Path, cutoff_ms: i64) -> bool {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = walker::read_dir(&dir) else { continue };
        let facts = DirFacts::from_entries(&entries);
        for entry in &entries {
            if entry.is_link() {
                continue;
            }
            if !entry.is_dir() {
                if entry.modified_ms >= cutoff_ms {
                    return true;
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
    false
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

fn check_entry(path: &Path, ctx: &RevalidationContext<'_>) -> EntryState {
    inspect(path, ctx.protector, Some(ctx.scan_started_at_ms))
}

/// Proteção de uma entrada (caminhos do usuário e embutidos), sem olhar datas: usada para terminar
/// um item que o app deixou pela metade.
pub fn find_protection(path: &Path, protector: &Protector, user_paths: &[String]) -> Option<String> {
    if let Some(reason) = protect::user_protection(path, user_paths) {
        return Some(reason);
    }
    match inspect(path, protector, None) {
        EntryState::Protected(reason) => Some(reason),
        _ => None,
    }
}

/// Percorre a entrada sem seguir links. Com `changed_since`, mudou desde a varredura: algum arquivo
/// ou pasta da entrada (ela inclusive) foi modificado depois do milissegundo em que ela começou.
/// Criar ou apagar algo numa pasta muda a data dela. As duas datas são truncadas em ms: o mesmo
/// milissegundo do início ainda é anterior à leitura da pasta pela varredura.
fn inspect(path: &Path, protector: &Protector, changed_since: Option<i64>) -> EntryState {
    let is_newer = |modified_ms: i64| changed_since.is_some_and(|since| modified_ms > since);
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return EntryState::Gone,
        Err(_) => return EntryState::Changed,
    };
    let entry = DirEntry {
        name: path.file_name().map(|n| n.to_os_string()).unwrap_or_default(),
        attributes: entry_attributes(&meta),
        size: meta.len(),
        modified_ms: modified_ms(&meta),
        file_id: 0,
    };
    // A varredura nunca lista um link como entrada: se virou link, não é mais o mesmo item.
    if entry.is_link() || is_newer(entry.modified_ms) {
        return EntryState::Changed;
    }
    if let Some(reason) = protector.builtin_reason(path, &entry) {
        return EntryState::Protected(i18n::t(reason));
    }
    if !entry.is_dir() {
        return EntryState::Unchanged;
    }
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        // Pasta sem permissão de leitura: igual na varredura; a remoção dela falha com o motivo.
        let Ok(children) = walker::read_dir(&dir) else { continue };
        for child in &children {
            let child_path = dir.join(&child.name);
            if let Some(reason) = protector.builtin_reason(&child_path, child) {
                return EntryState::Protected(i18n::t(reason));
            }
            if is_newer(child.modified_ms) {
                return EntryState::Changed;
            }
            if child.is_dir() && !child.is_link() {
                stack.push(child_path);
            }
        }
    }
    EntryState::Unchanged
}
