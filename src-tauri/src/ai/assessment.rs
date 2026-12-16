use crate::scan::{
    Candidate,
    catalog::{self, Category},
    evidence::Signals,
    residues,
};
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    Active,
    Unknown,
    Changed,
    Dependency,
    Offline,
    UniqueLog,
    Rotated,
    Shared,
    Output,
    Partial,
}

pub fn assess(c: &Candidate, facts: &Signals, offline: bool) -> Reason {
    if facts.active {
        return Reason::Active;
    }
    if !facts.usage_known || c.is_kept_by_ai() || c.protection.is_some() {
        return Reason::Unknown;
    }
    if facts.changed {
        return Reason::Changed;
    }
    match c.rule {
        catalog::NODE_MODULES if offline => Reason::Offline,
        catalog::NODE_MODULES if facts.manifest && facts.locked_by.is_some() => Reason::Dependency,
        residues::NPM | residues::FIREFOX if facts.rotated => Reason::Rotated,
        residues::NPM
        | residues::FIREFOX
        | catalog::CODEX_SESSIONS
        | catalog::CLAUDE_TRANSCRIPTS => Reason::UniqueLog,
        residues::RUSTUP if !offline => Reason::Partial,
        catalog::CARGO_TARGET | catalog::BUILD_OUTPUTS if c.project.is_some() => Reason::Output,
        _ if facts.shared => Reason::Shared,
        _ => Reason::Unknown,
    }
}

pub fn destination(c: &Candidate, reason: Reason, favorable: bool) -> &'static str {
    if !favorable
        || c.protection.is_some()
        || !matches!(
            reason,
            Reason::Dependency | Reason::Output | Reason::Partial | Reason::Rotated
        )
    {
        return "keep";
    }
    match c.category {
        Category::Uncertain => "quarantine",
        Category::Regenerable => "delete",
        _ => "keep",
    }
}
