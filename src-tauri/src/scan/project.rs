//! Projeto de um candidato e sinal de projeto ativo (RULE-03): commit ou arquivo modificado
//! nos últimos N dias (14 por padrão).
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use super::catalog::DirFacts;

pub const DAY_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub root: String,
    pub name: String,
    pub last_commit_ms: Option<i64>,
    /// Arquivo mais novo do projeto, fora das pastas candidatas, de `.git` e de `node_modules`.
    pub last_change_ms: Option<i64>,
    pub is_active: bool,
}

pub fn is_recent(at_ms: Option<i64>, now_ms: i64, days: u32) -> bool {
    at_ms.is_some_and(|at| now_ms - at < i64::from(days) * DAY_MS)
}

/// Data do último commit (`git log -1 --format=%ct`), ou `None` sem git ou sem commits.
pub fn last_commit_ms(root: &Path) -> Option<i64> {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(root)
        .args(["log", "-1", "--format=%ct"])
        .env("GIT_OPTIONAL_LOCKS", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: o app de bandeja não pisca console a cada projeto.
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let seconds: i64 = String::from_utf8_lossy(&output.stdout).trim().parse().ok()?;
    Some(seconds * 1000)
}

/// Raízes de projeto vistas na varredura e a mudança mais recente de cada uma.
#[derive(Default)]
pub struct ProjectIndex {
    git_roots: HashSet<PathBuf>,
    project_roots: HashSet<PathBuf>,
    newest: HashMap<PathBuf, i64>,
    commits: HashMap<PathBuf, Option<i64>>,
}

impl ProjectIndex {
    pub fn record_dir(&mut self, dir: &Path, facts: &DirFacts) {
        if facts.has_git {
            self.git_roots.insert(dir.to_path_buf());
        }
        if facts.is_project_root() {
            self.project_roots.insert(dir.to_path_buf());
        }
    }

    pub fn record_newest(&mut self, dir: &Path, newest_ms: Option<i64>) {
        if let Some(ms) = newest_ms
            && self.project_roots.contains(dir)
        {
            self.newest.insert(dir.to_path_buf(), ms);
        }
    }

    /// Projeto do candidato cujo pai é `parent`: o repositório git mais próximo; sem git,
    /// a raiz de projeto mais alta numa cadeia contínua de raízes acima do pai.
    pub fn root_for(&self, parent: &Path, scan_root: &Path) -> PathBuf {
        let mut dir = Some(parent);
        while let Some(current) = dir {
            if self.git_roots.contains(current) {
                return current.to_path_buf();
            }
            if current == scan_root {
                break;
            }
            dir = current.parent();
        }
        let mut root = parent;
        while let Some(up) = root.parent() {
            if !up.starts_with(scan_root) || !self.project_roots.contains(up) {
                break;
            }
            root = up;
        }
        root.to_path_buf()
    }

    pub fn resolve(&mut self, parent: &Path, scan_root: &Path, now_ms: i64, days: u32) -> ProjectInfo {
        let root = self.root_for(parent, scan_root);
        let last_commit_ms = if self.git_roots.contains(&root) {
            *self.commits.entry(root.clone()).or_insert_with(|| last_commit_ms(&root))
        } else {
            None
        };
        let last_change_ms = self.newest.get(&root).copied();
        ProjectInfo {
            name: root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| root.display().to_string()),
            root: root.display().to_string(),
            last_commit_ms,
            last_change_ms,
            is_active: is_recent(last_commit_ms, now_ms, days) || is_recent(last_change_ms, now_ms, days),
        }
    }
}
