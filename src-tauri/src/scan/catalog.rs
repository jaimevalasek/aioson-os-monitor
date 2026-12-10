//! Catálogo de regras do briefing: categoria, texto fixo, custo de regenerar, ação e detecção.
//!
//! A regra define a categoria do item (RULE-02). Os textos são os mostrados quando não há IA.
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::walker::DirEntry;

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

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleInfo {
    pub id: &'static str,
    pub category: Category,
    /// Agrupamento em "Maiores fontes no C:".
    pub source_key: &'static str,
    pub source_label: &'static str,
    pub explanation: &'static str,
    pub regen_cost: &'static str,
    pub action: &'static str,
    /// Comando oficial da ferramenta, quando a limpeza usa um (RULE-10).
    pub via: Option<&'static str>,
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

pub const QUARANTINE_ACTION: &str = "Vai para a quarentena e volta enquanto não expirar.";
const HISTORY_COST: &str = "Não se regenera. Na quarentena, volta enquanto não expirar.";

pub const RULES: &[RuleInfo] = &[
    RuleInfo {
        id: CARGO_TARGET,
        category: Category::Regenerable,
        source_key: CARGO_TARGET,
        source_label: "target do Cargo",
        explanation: "Pasta target com CACHEDIR.TAG e Cargo.toml no pai: saída de build do Cargo, recriada pelo próximo cargo build.",
        regen_cost: "O próximo cargo build recompila o projeto do zero: de segundos a vários minutos, conforme o projeto.",
        action: "Apaga a pasta de vez.",
        via: None,
    },
    RuleInfo {
        id: NODE_MODULES,
        category: Category::Regenerable,
        source_key: NODE_MODULES,
        source_label: "node_modules",
        explanation: "node_modules com package.json no pai: dependências instaladas pelo npm, pnpm ou yarn.",
        regen_cost: "Uma nova instalação (npm, pnpm ou yarn install) traz tudo de volta.",
        action: "Apaga a pasta de vez. Links e junções dentro dela são removidos; os alvos ficam intactos.",
        via: None,
    },
    RuleInfo {
        id: BUILD_OUTPUTS,
        category: Category::Regenerable,
        source_key: BUILD_OUTPUTS,
        source_label: "Saídas de build",
        explanation: "Saída de build ou de testes (dist, coverage, test-results) dentro de um projeto com manifesto.",
        regen_cost: "O próximo build ou a próxima rodada de testes gera de novo.",
        action: "Apaga a pasta de vez.",
        via: None,
    },
    RuleInfo {
        id: PNPM_STORE,
        category: Category::Regenerable,
        source_key: PNPM_STORE,
        source_label: "Store do pnpm",
        explanation: "Store compartilhado do pnpm. O pnpm store prune remove só os pacotes que nenhum projeto usa; o tamanho mostrado é a estimativa desses pacotes.",
        regen_cost: "Nenhum para os projetos atuais. Um pacote removido volta a ser baixado se algum projeto pedir.",
        action: "Roda o comando oficial pnpm store prune, sem apagar a pasta.",
        via: Some("pnpm store prune"),
    },
    RuleInfo {
        id: PLAYWRIGHT_BROWSERS,
        category: Category::Regenerable,
        source_key: PLAYWRIGHT_BROWSERS,
        source_label: "Navegadores do Playwright",
        explanation: "Versões antigas dos navegadores baixados pelo Playwright. A versão mais nova de cada navegador fica.",
        regen_cost: "npx playwright install baixa de novo se algum projeto pedir uma versão antiga: cerca de 1 min.",
        action: "Apaga as versões antigas de vez.",
        via: None,
    },
    RuleInfo {
        id: CARGO_REGISTRY,
        category: Category::Regenerable,
        source_key: CARGO_REGISTRY,
        source_label: "Registry do Cargo",
        explanation: "Arquivos .crate baixados e fontes extraídas pelo Cargo. O índice do registry fica.",
        regen_cost: "O próximo build Rust baixa e extrai de novo os crates que faltarem: alguns minutos, com rede.",
        action: "Apaga a pasta de vez.",
        via: None,
    },
    RuleInfo {
        id: USER_TEMP,
        category: Category::Regenerable,
        source_key: USER_TEMP,
        source_label: "Temp do usuário",
        explanation: "Itens da pasta Temp do usuário sem nenhuma mudança há mais de 7 dias.",
        regen_cost: "Nenhum. Um arquivo em uso faz só aquele item falhar.",
        action: "Apaga os itens de vez.",
        via: None,
    },
    RuleInfo {
        id: WINDOWS_TEMP,
        category: Category::Regenerable,
        source_key: WINDOWS_TEMP,
        source_label: "Temp do Windows",
        explanation: "Temporários do Windows e downloads já aplicados do Windows Update.",
        regen_cost: "Nenhum. O Windows Update baixa de novo só o que ainda precisar.",
        action: "Apaga o conteúdo de vez, com permissão de administrador (UAC).",
        via: None,
    },
    RuleInfo {
        id: RUSTUP_OLD_TOOLCHAINS,
        category: Category::Uncertain,
        source_key: RUSTUP_OLD_TOOLCHAINS,
        source_label: "Toolchains Rust antigas",
        explanation: "Toolchain Rust que nenhum rust-toolchain dos projetos varridos nem a padrão do rustup usa.",
        regen_cost: "rustup toolchain install baixa de novo se algum projeto pedir: cerca de 2 min.",
        action: QUARANTINE_ACTION,
        via: None,
    },
    RuleInfo {
        id: CODEX_SESSIONS,
        category: Category::Uncertain,
        source_key: "ai-sessions",
        source_label: "Sessões das CLIs de IA",
        explanation: "Sessões do Codex sem mudança há mais de 30 dias. Não são cache: servem para retomar conversas antigas.",
        regen_cost: HISTORY_COST,
        action: QUARANTINE_ACTION,
        via: None,
    },
    RuleInfo {
        id: CLAUDE_TRANSCRIPTS,
        category: Category::Uncertain,
        source_key: "ai-sessions",
        source_label: "Sessões das CLIs de IA",
        explanation: "Transcrições do Claude Code sem mudança há mais de 30 dias. As pastas memory\\ ficam de fora e seguem protegidas.",
        regen_cost: HISTORY_COST,
        action: QUARANTINE_ACTION,
        via: None,
    },
    RuleInfo {
        id: STRAY_PATH_DIRS,
        category: Category::Uncertain,
        source_key: STRAY_PATH_DIRS,
        source_label: "Pastas criadas por engano",
        explanation: "Pasta com nome de drive (C:) ou Program Files dentro de um projeto, criada por um script que recebeu um caminho convertido.",
        regen_cost: "Nenhum. Vale corrigir o script que a criou.",
        action: QUARANTINE_ACTION,
        via: None,
    },
    RuleInfo {
        id: RELEASE_ARTIFACTS,
        category: Category::Protected,
        source_key: RELEASE_ARTIFACTS,
        source_label: "release-artifacts",
        explanation: "Pode ser a única cópia de um instalador ou pacote já distribuído.",
        regen_cost: "Pode não ser possível gerar de novo a mesma versão.",
        action: "Nunca sai.",
        via: None,
    },
    RuleInfo {
        id: DOCKER_PRUNE,
        category: Category::Special,
        source_key: "docker",
        source_label: "Docker",
        explanation: "Cache de build, imagens órfãs e, se você escolher, imagens sem uso, containers parados e volumes anônimos do Docker.",
        regen_cost: "Imagens e cache voltam no próximo pull ou build.",
        action: "Comandos oficiais do docker, na tela Docker. Não entra no lote da revisão.",
        via: Some("docker"),
    },
    RuleInfo {
        id: DOCKER_VHDX_COMPACT,
        category: Category::Special,
        source_key: "docker",
        source_label: "Disco do Docker",
        explanation: "Disco virtual do Docker (docker_data.vhdx). Ele não encolhe sozinho depois do prune: precisa ser compactado.",
        regen_cost: "Nenhum para os dados. O Docker fica parado durante a compactação.",
        action: "Compactação na tela Docker, com permissão de administrador (UAC).",
        via: None,
    },
    RuleInfo {
        id: PROTECTED_PATH,
        category: Category::Protected,
        source_key: PROTECTED_PATH,
        source_label: "Caminhos protegidos",
        explanation: "Caminho protegido embutido: nunca pode ser marcado nem removido.",
        regen_cost: "Não se regenera.",
        action: "Nunca sai.",
        via: None,
    },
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
