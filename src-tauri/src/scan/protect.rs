//! Proteção (RULE-04): caminhos embutidos, caminhos do usuário (pasta ou padrão com curinga) e
//! pastas que contêm um protegido.
use std::path::Path;

use super::walker::DirEntry;
use crate::i18n;

const CLI_CONFIG_FILES: &[&str] = &["auth.json", "config.toml", "settings.json", ".credentials.json"];
const SQLITE_EXTENSIONS: &[&str] = &["sqlite", "sqlite3"];

/// Chaves dos motivos de proteção nos arquivos de idioma (o texto sai no idioma em uso).
const USER_PROTECTED_REASON: &str = "scan.protect.user";
const USER_CONTAINED_WHY: &str = "scan.protect.why.user";

/// Proteções embutidas, como a tela Configurações as mostra (não podem ser removidas): o caminho e
/// o sufixo da chave do motivo (`settings.protected.builtin.{id}`). Um caminho com palavras tem
/// também a chave `settings.protected.builtin.{id}_path`.
pub const BUILTIN_PROTECTIONS: &[(&str, &str)] = &[
    (r"**\release-artifacts", "release_artifacts"),
    (r"%USERPROFILE%\.claude\projects\*\memory", "claude_memory"),
    (r"**\.git", "git"),
    ("*.sqlite em uso", "sqlite"),
    (r"%USERPROFILE%\.codex\auth.json, config.toml", "cli_credentials"),
];

/// Forma canônica para comparar caminhos do Windows: minúsculas, `\` e sem barra no fim.
pub fn normalize(path: &str) -> String {
    let mut text = path.trim().replace('/', "\\").to_lowercase();
    while text.len() > 3 && text.ends_with('\\') {
        text.pop();
    }
    text
}

/// `path` é `base` ou está dentro dele (as duas formas já normalizadas).
pub fn is_within(path: &str, base: &str) -> bool {
    path == base || (path.starts_with(base) && path[base.len()..].starts_with('\\'))
}

/// Troca um `%VAR%` no começo pelo valor da variável; `None` quando ela não existe.
pub fn expand_vars(path: &str) -> Option<String> {
    let trimmed = path.trim();
    let Some(rest) = trimmed.strip_prefix('%') else {
        return Some(trimmed.to_string());
    };
    let end = rest.find('%')?;
    let value = std::env::var(&rest[..end]).ok().filter(|v| !v.is_empty())?;
    Some(format!("{value}{}", &rest[end + 1..]))
}

pub fn has_wildcard(path: &str) -> bool {
    path.contains('*')
}

/// `name` casa com `pattern`, em que `*` vale qualquer trecho (os dois já em minúsculas).
fn segment_matches(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut pi, mut ni) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ni < n.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ni));
            pi += 1;
        } else if pi < p.len() && p[pi] == n[ni] {
            pi += 1;
            ni += 1;
        } else if let Some((star_pi, star_ni)) = star {
            pi = star_pi + 1;
            ni = star_ni + 1;
            star = Some((star_pi, star_ni + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// O caminho casa com o padrão ou está dentro de um caminho que casa; `**` vale qualquer número
/// de pastas.
fn segments_within(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => true,
        Some((&"**", rest)) => (0..=path.len()).any(|skip| segments_within(rest, &path[skip..])),
        Some((segment, rest)) => path
            .split_first()
            .is_some_and(|(name, tail)| segment_matches(segment, name) && segments_within(rest, tail)),
    }
}

/// `path` casa com o padrão `pattern` ou está dentro de algo que casa (as duas formas normalizadas).
pub fn pattern_covers(pattern: &str, path: &str) -> bool {
    let pattern: Vec<&str> = pattern.split('\\').collect();
    let path: Vec<&str> = path.split('\\').collect();
    segments_within(&pattern, &path)
}

fn normalize_path(path: &Path) -> String {
    normalize(&path.to_string_lossy())
}

/// Motivo mostrado na revisão para uma pasta candidata que contém um caminho protegido; `why` é a
/// chave do motivo da entrada protegida.
pub fn containment_reason(candidate: &Path, hit: &Path, why: &str) -> String {
    let relative = hit.strip_prefix(candidate).unwrap_or(hit);
    i18n::t_with("scan.protect.contains", &[("path", &relative.display()), ("why", &i18n::t(why))])
}

/// Abrir sem compartilhamento falha com violação de compartilhamento quando outro processo usa o arquivo.
#[cfg(windows)]
pub fn is_file_in_use(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    match std::fs::OpenOptions::new().read(true).share_mode(0).open(path) {
        Ok(_) => false,
        Err(err) => err.raw_os_error() == Some(ERROR_SHARING_VIOLATION),
    }
}

#[cfg(not(windows))]
pub fn is_file_in_use(_path: &Path) -> bool {
    false
}

pub struct Protector {
    claude_projects: String,
    cli_homes: Vec<String>,
    user_paths: Vec<String>,
    /// Padrões do usuário com curinga, já expandidos e normalizados.
    user_patterns: Vec<String>,
}

impl Protector {
    pub fn new(claude_home: &Path, codex_home: &Path, user_paths: &[String]) -> Self {
        let user_patterns = user_paths
            .iter()
            .filter_map(|raw| expand_vars(raw))
            .map(|path| normalize(&path))
            .filter(|path| has_wildcard(path))
            .collect();
        Self {
            claude_projects: normalize_path(&claude_home.join("projects")),
            cli_homes: vec![normalize_path(claude_home), normalize_path(codex_home)],
            user_paths: user_paths.to_vec(),
            user_patterns,
        }
    }

    /// Motivo de uma entrada achada dentro de um candidato: as proteções embutidas e os padrões
    /// com curinga do usuário (um caminho sem curinga já é checado sem ler o disco).
    pub fn probe_reason(&self, path: &Path, entry: &DirEntry) -> Option<&'static str> {
        self.builtin_reason(path, entry).or_else(|| {
            if self.user_patterns.is_empty() {
                return None;
            }
            let normalized = normalize_path(path);
            self.user_patterns
                .iter()
                .any(|pattern| pattern_covers(pattern, &normalized))
                .then_some(USER_CONTAINED_WHY)
        })
    }

    /// Chave do motivo embutido de uma entrada achada dentro de um candidato, ou `None`.
    pub fn builtin_reason(&self, path: &Path, entry: &DirEntry) -> Option<&'static str> {
        if entry.name_is(".git") {
            return Some("scan.protect.why.git");
        }
        if entry.is_dir() {
            if entry.name_is("release-artifacts") {
                return Some("scan.protect.why.release_artifacts");
            }
            if entry.name_is("memory") && self.is_claude_project_child(path) {
                return Some("scan.protect.why.claude_memory");
            }
            return None;
        }
        if CLI_CONFIG_FILES.iter().any(|name| entry.name_is(name))
            && let Some(parent) = path.parent()
            && self.cli_homes.contains(&normalize_path(parent))
        {
            return Some("scan.protect.why.cli_credentials");
        }
        let is_sqlite = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| SQLITE_EXTENSIONS.iter().any(|s| ext.eq_ignore_ascii_case(s)));
        if is_sqlite && is_file_in_use(path) {
            return Some("scan.protect.why.sqlite");
        }
        None
    }

    /// `path` é `<claude>\projects\<projeto>\<algo>`.
    fn is_claude_project_child(&self, path: &Path) -> bool {
        path.parent()
            .and_then(Path::parent)
            .is_some_and(|grandparent| normalize_path(grandparent) == self.claude_projects)
    }

    /// Proteção pelos caminhos do usuário: o candidato está dentro de um, ou contém um.
    pub fn user_reason(&self, candidate: &Path) -> Option<String> {
        user_protection(candidate, &self.user_paths)
    }
}

/// Proteção de um candidato pelos caminhos do usuário: o candidato está num caminho protegido
/// (ou num que casa com um padrão), ou contém um caminho protegido sem curinga.
pub fn user_protection(candidate: &Path, user_paths: &[String]) -> Option<String> {
    let candidate_norm = normalize_path(candidate);
    let mut contained: Option<String> = None;
    for raw in user_paths {
        let Some(expanded) = expand_vars(raw) else {
            continue;
        };
        let norm = normalize(&expanded);
        if norm.is_empty() {
            continue;
        }
        if has_wildcard(&norm) {
            if pattern_covers(&norm, &candidate_norm) {
                return Some(i18n::t(USER_PROTECTED_REASON));
            }
            continue;
        }
        if is_within(&candidate_norm, &norm) {
            return Some(i18n::t(USER_PROTECTED_REASON));
        }
        if contained.is_none() && is_within(&norm, &candidate_norm) {
            contained = Some(expanded);
        }
    }
    contained.map(|path| containment_reason(candidate, Path::new(&path), USER_CONTAINED_WHY))
}
