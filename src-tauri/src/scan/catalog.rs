//! Catálogo de regras do briefing: categoria, texto fixo, custo de regenerar, ação e detecção.
//!
//! A regra define a categoria do item (RULE-02). Os textos, mostrados quando não há IA, ficam nos
//! arquivos de idioma (`rule.{id}.*`).
use std::path::Path;

use serde::ser::{SerializeStruct, Serializer};
use serde::{Deserialize, Serialize};

use super::walker::DirEntry;
use crate::i18n;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    /// Apagado de vez depois da confirmação.
    Regenerable,
    /// Vai para a quarentena.
    Uncertain,
    /// Nunca pode ser marcado.
    Protected,
    /// Fluxo próprio (Docker).
    Special,
}

/// Uma regra do catálogo. Os textos (rótulo da fonte, explicação, custo de regenerar e ação) saem do
/// arquivo do idioma em uso pela chave `rule.{id}.*` (CAP-app-i18n-backend-text); nenhuma decisão
/// depende deles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RuleInfo {
    pub id: &'static str,
    pub category: Category,
    /// Agrupamento em "Maiores fontes no C:".
    pub source_key: &'static str,
    /// Comando oficial da ferramenta, quando a limpeza usa um (RULE-10).
    pub via: Option<&'static str>,
}

/// Os campos de texto de cada regra no arquivo de idioma.
pub const RULE_TEXT_FIELDS: [&str; 4] = ["label", "explanation", "regen_cost", "action"];

impl RuleInfo {
    pub const fn new(id: &'static str, category: Category, source_key: &'static str, via: Option<&'static str>) -> Self {
        Self { id, category, source_key, via }
    }

    pub fn text_key(&self, field: &str) -> String {
        format!("rule.{}.{field}", self.id)
    }

    fn text(&self, field: &str) -> String {
        i18n::t(&self.text_key(field))
    }

    pub fn source_label(&self) -> String {
        self.text("label")
    }

    pub fn explanation(&self) -> String {
        self.text("explanation")
    }

    pub fn regen_cost(&self) -> String {
        self.text("regen_cost")
    }

    pub fn action(&self) -> String {
        self.text("action")
    }
}

/// Mesmo formato de antes para as telas; os textos vêm no idioma em uso na hora de enviar, então a
/// lista acompanha uma troca de idioma sem nova varredura.
impl Serialize for RuleInfo {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = serializer.serialize_struct("RuleInfo", 8)?;
        out.serialize_field("id", self.id)?;
        out.serialize_field("category", &self.category)?;
        out.serialize_field("sourceKey", self.source_key)?;
        out.serialize_field("sourceLabel", &self.source_label())?;
        out.serialize_field("explanation", &self.explanation())?;
        out.serialize_field("regenCost", &self.regen_cost())?;
        out.serialize_field("action", &self.action())?;
        out.serialize_field("via", &self.via)?;
        out.end()
    }
}

pub const CARGO_TARGET: &str = "cargo-target";
pub const NODE_MODULES: &str = "node-modules";
pub const BUILD_OUTPUTS: &str = "build-outputs";
pub const PNPM_STORE: &str = "pnpm-store";
pub const PLAYWRIGHT_BROWSERS: &str = "playwright-browsers";
pub const CARGO_REGISTRY: &str = "cargo-registry";
pub const USER_TEMP: &str = "user-temp";
pub const WINDOWS_TEMP: &str = "windows-temp";
pub const RUSTUP_OLD_TOOLCHAINS: &str = "rustup-old-toolchains";
pub const CODEX_SESSIONS: &str = "codex-sessions";
pub const CLAUDE_TRANSCRIPTS: &str = "claude-transcripts";
pub const STRAY_PATH_DIRS: &str = "stray-path-dirs";
pub const RELEASE_ARTIFACTS: &str = "release-artifacts";
pub const DOCKER_PRUNE: &str = "docker-prune";
pub const DOCKER_VHDX_COMPACT: &str = "docker-vhdx-compact";
/// Caminho protegido embutido listado na revisão (ex.: `memory\` do Claude Code).
pub const PROTECTED_PATH: &str = "protected-path";

const fn own(id: &'static str, category: Category) -> RuleInfo {
    RuleInfo::new(id, category, id, None)
}

pub const RULES: &[RuleInfo] = &[
    own(CARGO_TARGET, Category::Regenerable),
    own(NODE_MODULES, Category::Regenerable),
    own(BUILD_OUTPUTS, Category::Regenerable),
    RuleInfo::new(PNPM_STORE, Category::Regenerable, PNPM_STORE, Some("pnpm store prune")),
    own(PLAYWRIGHT_BROWSERS, Category::Regenerable),
    own(CARGO_REGISTRY, Category::Regenerable),
    own(USER_TEMP, Category::Regenerable),
    own(WINDOWS_TEMP, Category::Regenerable),
    own(RUSTUP_OLD_TOOLCHAINS, Category::Uncertain),
    RuleInfo::new(CODEX_SESSIONS, Category::Uncertain, "ai-sessions", None),
    RuleInfo::new(CLAUDE_TRANSCRIPTS, Category::Uncertain, "ai-sessions", None),
    own(STRAY_PATH_DIRS, Category::Uncertain),
    own(RELEASE_ARTIFACTS, Category::Protected),
    RuleInfo::new(DOCKER_PRUNE, Category::Special, "docker", Some("docker")),
    RuleInfo::new(DOCKER_VHDX_COMPACT, Category::Special, "docker", None),
    own(PROTECTED_PATH, Category::Protected),
];

/// Regras do briefing seguidas das regras do catálogo ampliado pela pesquisa.
pub fn all_rules() -> &'static [RuleInfo] {
    static ALL: std::sync::OnceLock<Vec<RuleInfo>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| RULES.iter().chain(super::catalog_extended::EXTENDED_RULES).copied().collect())
}

pub fn rule(id: &str) -> &'static RuleInfo {
    all_rules()
        .iter()
        .find(|rule| rule.id == id)
        .unwrap_or_else(|| panic!("unknown catalog rule {id}"))
}

/// Arquivos que fazem de uma pasta a raiz de um projeto.
const MANIFESTS: &[&str] = &[
    "package.json",
    "Cargo.toml",
    "pyproject.toml",
    "setup.py",
    "go.mod",
    "composer.json",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "deno.json",
    "Gemfile",
    "mix.exs",
];

const BUILD_OUTPUT_NAMES: &[&str] = &["dist", "coverage", "test-results"];

/// Pastas de editor cujo `extensions` guarda extensões instaladas (RULE-14).
const EDITOR_DIRS: &[&str] = &[
    ".vscode",
    ".vscode-insiders",
    ".vscode-oss",
    ".vscode-server",
    ".cursor",
    ".windsurf",
    ".antigravity",
];

/// O que a varredura sabe de uma pasta pelas suas entradas.
#[derive(Debug, Default, Clone)]
pub struct DirFacts {
    pub has_cargo_toml: bool,
    pub has_package_json: bool,
    pub has_manifest: bool,
    pub has_git: bool,
    /// Nome do arquivo `rust-toolchain` ou `rust-toolchain.toml`, quando existe.
    pub toolchain_file: Option<&'static str>,
}

impl DirFacts {
    pub fn from_entries(entries: &[DirEntry]) -> Self {
        let mut facts = DirFacts::default();
        for entry in entries {
            if entry.name_is(".git") {
                facts.has_git = true;
                continue;
            }
            if entry.is_dir() {
                continue;
            }
            if entry.name_is("Cargo.toml") {
                facts.has_cargo_toml = true;
            }
            if entry.name_is("package.json") {
                facts.has_package_json = true;
            }
            if MANIFESTS.iter().any(|m| entry.name_is(m)) {
                facts.has_manifest = true;
            }
            if entry.name_is("rust-toolchain.toml") {
                facts.toolchain_file = Some("rust-toolchain.toml");
            } else if entry.name_is("rust-toolchain") && facts.toolchain_file.is_none() {
                facts.toolchain_file = Some("rust-toolchain");
            }
        }
        facts
    }

    /// Raiz de projeto: tem manifesto ou repositório git.
    pub fn is_project_root(&self) -> bool {
        self.has_manifest || self.has_git
    }
}

/// Regra de projeto que casa com a pasta `entry`, filha de `parent_dir` (RULE-14: o pai é raiz de projeto).
pub fn match_project_dir(
    parent_dir: &Path,
    entry: &DirEntry,
    parent: &DirFacts,
    in_project: bool,
) -> Option<&'static str> {
    let name = entry.name_str()?;
    if name.eq_ignore_ascii_case("target") && parent.has_cargo_toml {
        let tag = parent_dir.join(&entry.name).join("CACHEDIR.TAG");
        return tag.is_file().then_some(CARGO_TARGET);
    }
    if name.eq_ignore_ascii_case("node_modules") {
        return parent.has_package_json.then_some(NODE_MODULES);
    }
    if BUILD_OUTPUT_NAMES.iter().any(|n| name.eq_ignore_ascii_case(n)) && parent.has_manifest {
        return Some(BUILD_OUTPUTS);
    }
    if name.eq_ignore_ascii_case("release-artifacts") && parent.is_project_root() {
        return Some(RELEASE_ARTIFACTS);
    }
    if in_project && is_stray_name(name) {
        return Some(STRAY_PATH_DIRS);
    }
    None
}

/// Nome de pasta que só aparece num projeto por engano: uma letra de drive (`C:`, que o Git Bash
/// grava com o caractere privado U+F03A no lugar dos dois-pontos) ou `Program Files`.
pub fn is_stray_name(name: &str) -> bool {
    let mut chars = name.chars();
    if let (Some(letter), Some(colon), None) = (chars.next(), chars.next(), chars.next())
        && letter.is_ascii_alphabetic()
        && (colon == ':' || colon == '\u{F03A}')
    {
        return true;
    }
    name.eq_ignore_ascii_case("Program Files") || name.eq_ignore_ascii_case("Program Files (x86)")
}

/// A pasta `extensions` de um editor: nada dentro dela é projeto do usuário (RULE-14).
pub fn is_extension_dir(parent_dir: &Path, name: &str) -> bool {
    name.eq_ignore_ascii_case("extensions")
        && parent_dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|parent| EDITOR_DIRS.iter().any(|e| parent.eq_ignore_ascii_case(e)))
}

/// Canal de um arquivo `rust-toolchain` (texto puro) ou `rust-toolchain.toml` (`channel = "…"`).
pub fn parse_toolchain_channel(text: &str) -> Option<String> {
    let unquote = |value: &str| value.trim().trim_matches('"').trim_matches('\'').trim().to_string();
    if text.contains('[') || text.contains('=') {
        return text
            .lines()
            .filter_map(|line| line.split_once('='))
            .find(|(key, _)| key.trim() == "channel")
            .map(|(_, value)| unquote(value))
            .filter(|channel| !channel.is_empty());
    }
    text.lines().map(str::trim).find(|line| !line.is_empty()).map(unquote)
}

/// A pasta de toolchain (`1.89.0-x86_64-pc-windows-msvc`) é usada por algum canal referenciado.
pub fn toolchain_is_referenced(dir_name: &str, channels: &[String]) -> bool {
    channels.iter().any(|channel| {
        let channel = channel.to_ascii_lowercase();
        let dir = dir_name.to_ascii_lowercase();
        dir == channel || dir.starts_with(&format!("{channel}-"))
    })
}

/// Versões antigas em `ms-playwright`: de cada família (`chromium`, `chromium_headless_shell`, …)
/// fica a de número maior; as demais são devolvidas.
pub fn playwright_old_versions(names: &[String]) -> Vec<String> {
    let parsed: Vec<(&str, u64, &String)> = names
        .iter()
        .filter_map(|name| {
            let (family, version) = name.rsplit_once('-')?;
            let version = version.parse::<u64>().ok()?;
            (!family.is_empty() && !family.starts_with('.')).then_some((family, version, name))
        })
        .collect();
    let mut old: Vec<String> = parsed
        .iter()
        .filter(|(family, version, _)| {
            parsed
                .iter()
                .any(|(other_family, other_version, _)| other_family == family && other_version > version)
        })
        .map(|(_, _, name)| (*name).clone())
        .collect();
    old.sort();
    old
}
