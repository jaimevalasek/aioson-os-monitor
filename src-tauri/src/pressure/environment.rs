//! O que as árvores precisam do disco: o projeto de uma pasta (a pasta mais próxima com `.git` ou
//! `.aioson`) e o servidor de preview que o `.aioson/preview.json` do projeto declara rodando.
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Projeto de uma pasta: a raiz e o nome mostrado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRef {
    pub root: PathBuf,
    pub name: String,
}

/// O que as árvores precisam do disco: o projeto de uma pasta e o preview declarado nele.
pub trait Environment {
    fn project_of(&mut self, dir: &Path) -> ProjectRef;
    /// Porta do servidor de preview que o `.aioson/preview.json` do projeto declara rodando.
    fn preview_port(&mut self, project_root: &Path) -> Option<u16>;
}

/// O disco de verdade: a raiz do projeto é a pasta mais próxima com `.git` ou `.aioson`.
#[derive(Debug, Default)]
pub struct FsEnvironment {
    projects: HashMap<PathBuf, ProjectRef>,
}

impl Environment for FsEnvironment {
    fn project_of(&mut self, dir: &Path) -> ProjectRef {
        if let Some(found) = self.projects.get(dir) {
            return found.clone();
        }
        let root = dir
            .ancestors()
            .take(8)
            .filter(|candidate| candidate.parent().is_some())
            .find(|candidate| candidate.join(".git").exists() || candidate.join(".aioson").is_dir())
            .unwrap_or(dir)
            .to_path_buf();
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.to_string_lossy().into_owned());
        let found = ProjectRef { root, name };
        self.projects.insert(dir.to_path_buf(), found.clone());
        found
    }

    fn preview_port(&mut self, project_root: &Path) -> Option<u16> {
        let text = fs::read_to_string(project_root.join(".aioson").join("preview.json")).ok()?;
        let value: serde_json::Value = serde_json::from_str(&text).ok()?;
        if value.get("running").and_then(serde_json::Value::as_bool) != Some(true) {
            return None;
        }
        value.get("port").and_then(serde_json::Value::as_u64).and_then(|port| u16::try_from(port).ok())
    }
}
