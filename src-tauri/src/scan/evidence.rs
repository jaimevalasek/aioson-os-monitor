use super::{Candidate, catalog, protect, residues, walker};
use crate::pressure::{autoclean, processes::ProcessTable};
use serde::Serialize;
use std::path::Path;

#[derive(Default, Clone, Debug, Serialize, PartialEq)]
pub struct Signals {
    pub active: bool,
    pub usage_known: bool,
    pub changed: bool,
    pub shared: bool,
    pub manifest: bool,
    pub locked_by: Option<&'static str>,
    pub lockfile: Option<&'static str>,
    pub rotated: bool,
}

fn real_file(path: &Path) -> bool {
    !walker::is_link(path) && path.is_file()
}

fn dependency_signals(dir: &Path, signals: &mut Signals) {
    signals.manifest = real_file(&dir.join("package.json"));
    let mut locks = [
        ("package-lock.json", "npm"),
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
    ]
    .into_iter()
    .filter(|(file, _)| {
        real_file(&dir.join(file)) && dir.join(file).metadata().is_ok_and(|meta| meta.len() > 0)
    });
    if let Some((file, manager)) = locks.next()
        && locks.next().is_none()
    {
        signals.locked_by = Some(manager);
        signals.lockfile = Some(file);
    }
    signals.changed |= dir.join("patches").exists();
}

pub fn inspect(c: &Candidate, table: Option<&ProcessTable>, scan_ms: i64, days: u32) -> Signals {
    let path = Path::new(&c.path);
    let shared = autoclean::tool_for_rule(c.rule);
    let mut facts = Signals {
        active: c.is_active,
        usage_known: table.is_some(),
        shared: shared.is_some() || c.rule.contains("cache"),
        changed: c.unread_count > 0 || c.newest_ms.is_none_or(|ms| ms <= 0 || ms > scan_ms),
        ..Default::default()
    };
    if path
        .ancestors()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .any(walker::is_link)
        || !path.exists()
    {
        facts.changed = true;
        return facts;
    }
    if c.rule == catalog::NODE_MODULES
        && let Some(parent) = path.parent()
    {
        dependency_signals(parent, &mut facts);
        facts.changed |= super::project::is_recent(c.newest_ms, scan_ms, days);
    }
    if matches!(c.rule, residues::NPM | residues::FIREFOX)
        && let Some(parent) = path.parent()
    {
        facts.rotated = walker::read_dir(parent).is_ok_and(|entries| {
            entries.iter().any(|e| {
                !e.is_link()
                    && !e.is_dir()
                    && e.size > 0
                    && e.modified_ms > c.newest_ms.unwrap_or_default()
                    && if c.rule == residues::FIREFOX {
                        e.name_is("last-update.log")
                    } else {
                        e.name_str().is_some_and(|s| s.ends_with("-debug-0.log"))
                    }
            })
        });
    }
    if let Some(table) = table {
        let path = c.project.as_ref().map_or(&c.path, |p| &p.root);
        facts.active |= in_use_now(c.rule, path, table)
            || (c.rule == catalog::CARGO_TARGET
                && table
                    .processes
                    .iter()
                    .any(|p| matches!(p.name.as_str(), "rustc.exe" | "cargo.exe")));
    }
    facts
}

/// A recent project can be idle. A running process must reference this project, or use a shared tool.
pub fn in_use_now(rule: &str, path: &str, table: &ProcessTable) -> bool {
    let base = protect::normalize(path);
    autoclean::tool_for_rule(rule)
        .is_some_and(|tool| autoclean::running_tools(table).contains(&tool))
        || table.processes.iter().any(|p| {
            p.cwd
                .iter()
                .chain(&p.exe)
                .any(|d| protect::is_within(&protect::normalize(&d.to_string_lossy()), &base))
                || p.cmd.iter().any(|arg| {
                    let arg = protect::normalize(arg);
                    arg.match_indices(&base).any(|(start, matched)| {
                        let tail = &arg[start + matched.len()..];
                        tail.is_empty() || tail.starts_with(['\\', '"', ' ', '\''])
                    })
                })
                || match rule {
                    residues::FIREFOX => matches!(p.name.as_str(), "firefox.exe" | "updater.exe"),
                    residues::NPM => p.cmd.iter().any(|a| a.ends_with("npm-cli.js")),
                    residues::RUSTUP | catalog::RUSTUP_OLD_TOOLCHAINS => p.name == "rustup.exe",
                    _ => false,
                }
        })
}
