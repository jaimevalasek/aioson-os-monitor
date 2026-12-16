//! Locais do catálogo fora das raízes de projeto: store do pnpm, Playwright, Cargo, rustup,
//! Temp do usuário e do Windows, sessões das CLIs de IA e o disco do Docker.
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::catalog::{self, PROTECTED_PATH};
use super::catalog_extended::ExtendedLocations;
use super::project::DAY_MS;
use super::walker::{self, DirEntry, Measure, is_real_dir};
use super::{Candidate, Work};
use crate::docker::{registry, vhdx, wsl};
use crate::i18n;

const USER_TEMP_DAYS: u32 = 7;
const AI_HISTORY_DAYS: u32 = 30;

#[derive(Debug, Clone, PartialEq)]
pub struct Locations {
    pub user_profile: PathBuf,
    pub local_app_data: PathBuf,
    pub app_data: PathBuf,
    pub windows_dir: PathBuf,
    pub program_files: Vec<PathBuf>,
    pub cargo_home: PathBuf,
    pub rustup_home: PathBuf,
    pub codex_home: PathBuf,
    pub claude_home: PathBuf,
    pub pnpm_store: PathBuf,
    pub playwright_dir: PathBuf,
    pub user_temp: PathBuf,
    /// `BasePath` da distro `docker-desktop` no registro `Lxss` (só em `from_env`).
    pub docker_distro_base: Option<PathBuf>,
    /// Locais do catálogo ampliado (caches de pacotes, Hugging Face, raiz do drive).
    pub extended: ExtendedLocations,
}

impl Locations {
    /// Locais padrão das ferramentas a partir das pastas do usuário e do Windows.
    pub fn new(
        user_profile: PathBuf,
        local_app_data: PathBuf,
        app_data: PathBuf,
        windows_dir: PathBuf,
        program_files: Vec<PathBuf>,
    ) -> Self {
        Self {
            cargo_home: user_profile.join(".cargo"),
            rustup_home: user_profile.join(".rustup"),
            codex_home: user_profile.join(".codex"),
            claude_home: user_profile.join(".claude"),
            pnpm_store: local_app_data.join("pnpm").join("store"),
            playwright_dir: local_app_data.join("ms-playwright"),
            user_temp: local_app_data.join("Temp"),
            docker_distro_base: None,
            extended: ExtendedLocations::new(&user_profile, &local_app_data, &windows_dir),
            user_profile,
            local_app_data,
            app_data,
            windows_dir,
            program_files,
        }
    }

    /// Locais desta máquina, pelas variáveis do Windows e das próprias ferramentas
    /// (`CARGO_HOME`, `RUSTUP_HOME`, `CODEX_HOME`, `CLAUDE_CONFIG_DIR`, `PLAYWRIGHT_BROWSERS_PATH`).
    pub fn from_env() -> Result<Self, String> {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let required = |name: &str| var(name).ok_or_else(|| i18n::t_with("scan.env_missing", &[("name", &name)]));
        let windows_dir = var("SystemRoot").or_else(|| var("windir")).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let program_files = ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|n| var(n)).collect();
        let mut locations = Self::new(
            required("USERPROFILE")?,
            required("LOCALAPPDATA")?,
            required("APPDATA")?,
            windows_dir,
            program_files,
        );
        if let Some(dir) = var("CARGO_HOME") {
            locations.cargo_home = dir;
        }
        if let Some(dir) = var("RUSTUP_HOME") {
            locations.rustup_home = dir;
        }
        if let Some(dir) = var("CODEX_HOME") {
            locations.codex_home = dir;
        }
        if let Some(dir) = var("CLAUDE_CONFIG_DIR") {
            locations.claude_home = dir;
        }
        if let Some(dir) = var("PLAYWRIGHT_BROWSERS_PATH").filter(|d| d.as_os_str() != "0") {
            locations.playwright_dir = dir;
        }
        locations.extended.apply_env(&var, crate::batch::actions::is_on_path);
        locations.docker_distro_base = wsl::docker_distro_base(&registry::wsl_distros());
        Ok(locations)
    }

    /// Pastas onde uma raiz extra não pode ficar nem conter (RULE-14).
    pub fn forbidden_root_dirs(&self) -> Vec<&Path> {
        let mut dirs: Vec<&Path> = vec![&self.windows_dir, &self.app_data, &self.local_app_data];
        dirs.extend(self.program_files.iter().map(PathBuf::as_path));
        dirs.extend([
            self.cargo_home.as_path(),
            &self.rustup_home,
            &self.codex_home,
            &self.claude_home,
            &self.pnpm_store,
            &self.playwright_dir,
            &self.user_temp,
        ]);
        dirs
    }

    /// Pastas do catálogo ampliado fora do AppData que uma raiz extra não pode conter.
    pub fn forbidden_extended_dirs(&self) -> Vec<PathBuf> {
        self.extended.forbidden_root_dirs(&self.user_profile)
    }
}

fn names_of_dirs(entries: &[DirEntry]) -> Vec<String> {
    entries
        .iter()
        .filter(|e| e.is_dir() && !e.is_link())
        .filter_map(|e| e.name_str().map(str::to_string))
        .collect()
}

/// Store do pnpm, medido antes das raízes: os arquivos que os `node_modules` compartilham por
/// hard link ficam com o store, e o tamanho final do item é a estimativa do `pnpm store prune`.
pub fn pnpm_store(work: &mut Work<'_>, locations: &Locations) -> Option<Candidate> {
    let store = &locations.pnpm_store;
    if !is_real_dir(store) {
        return None;
    }
    let measure = work.measure(store, true);
    let mut candidate = Candidate::new(catalog::PNPM_STORE, store, vec![store.clone()], &measure);
    candidate.total_bytes = Some(measure.bytes);
    Some(candidate)
}

pub fn playwright_browsers(work: &mut Work<'_>, locations: &Locations) -> Option<Candidate> {
    let dir = &locations.playwright_dir;
    if !is_real_dir(dir) {
        return None;
    }
    let entries = work.list(dir)?;
    let old = catalog::playwright_old_versions(&names_of_dirs(&entries));
    if old.is_empty() {
        return None;
    }
    let paths: Vec<PathBuf> = old.iter().map(|name| dir.join(name)).collect();
    let mut total = Measure::default();
    for path in &paths {
        total.add(&work.measure(path, false));
    }
    Some(Candidate::new(catalog::PLAYWRIGHT_BROWSERS, dir, paths, &total).with_label(i18n::t_with("scan.label.playwright_old", &[("versions", &old.join(", "))])))
}

pub fn cargo_registry(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    ["cache", "src"]
        .iter()
        .map(|name| locations.cargo_home.join("registry").join(name))
        .filter(|path| is_real_dir(path))
        .map(|path| {
            let measure = work.measure(&path, false);
            Candidate::new(catalog::CARGO_REGISTRY, &path, vec![path.clone()], &measure)
        })
        .filter(|c| c.size_bytes > 0)
        .collect()
}

/// Itens de primeiro nível da Temp do usuário sem nenhuma mudança há mais de 7 dias.
pub fn user_temp(work: &mut Work<'_>, locations: &Locations) -> Option<Candidate> {
    let dir = &locations.user_temp;
    if !is_real_dir(dir) {
        return None;
    }
    let cutoff = work.now_ms - i64::from(USER_TEMP_DAYS) * DAY_MS;
    let mut paths = Vec::new();
    let mut total = Measure::default();
    for entry in work.list(dir)? {
        if entry.is_link() {
            continue;
        }
        let measure = work.measure_entry(dir, &entry);
        let newest = measure.newest_ms.unwrap_or(entry.modified_ms).max(entry.modified_ms);
        if newest < cutoff && measure.protected_hit.is_none() && measure.unread == 0 {
            paths.push(dir.join(&entry.name));
            total.add(&measure);
        }
    }
    if paths.is_empty() {
        return None;
    }
    let mut candidate = Candidate::new(catalog::USER_TEMP, dir, paths, &total).with_label(i18n::t("scan.label.user_temp"));
    candidate.older_than_days = Some(USER_TEMP_DAYS);
    Some(candidate)
}

/// Conteúdo de `C:\Windows\Temp` e de `SoftwareDistribution\Download` (limpo sob UAC na execução).
pub fn windows_temp(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    let dirs = [
        locations.windows_dir.join("Temp"),
        locations.windows_dir.join("SoftwareDistribution").join("Download"),
    ];
    let mut candidates = Vec::new();
    for dir in dirs.iter().filter(|d| is_real_dir(d)) {
        let Some(entries) = work.list(dir) else { continue };
        let mut paths = Vec::new();
        let mut total = Measure::default();
        for entry in entries.iter().filter(|e| !e.is_link()) {
            let measure = work.measure_entry(dir, entry);
            if measure.protected_hit.is_none() {
                paths.push(dir.join(&entry.name));
                total.unread += measure.unread;
                total.bytes += measure.bytes;
                total.newest_ms = walker::newest(total.newest_ms, measure.newest_ms);
            }
        }
        if total.bytes > 0 {
            candidates.push(Candidate::new(catalog::WINDOWS_TEMP, dir, paths, &total).with_label(i18n::t("scan.label.windows_temp")));
        }
    }
    candidates
}

/// Toolchain padrão e overrides de `<rustup>\settings.toml`; `None` quando o arquivo não informa a padrão.
pub(crate) fn rustup_channels(rustup_home: &Path) -> Option<Vec<String>> {
    let text = fs::read_to_string(rustup_home.join("settings.toml")).ok()?;
    let mut channels = Vec::new();
    let mut in_overrides = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_overrides = line == "[overrides]";
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim().trim_matches('"').to_string();
        if in_overrides || key.trim() == "default_toolchain" {
            channels.push(value);
        }
    }
    let has_default = text.lines().any(|l| l.trim_start().starts_with("default_toolchain"));
    has_default.then_some(channels)
}

/// Toolchains que nem a padrão, nem os overrides, nem um `rust-toolchain` dos projetos usam.
pub fn rustup_old_toolchains(work: &mut Work<'_>, locations: &Locations, project_channels: &[String]) -> Vec<Candidate> {
    let dir = locations.rustup_home.join("toolchains");
    if !is_real_dir(&dir) {
        return Vec::new();
    }
    // Sem saber a toolchain padrão, nenhuma é listada.
    let Some(mut channels) = rustup_channels(&locations.rustup_home) else {
        return Vec::new();
    };
    channels.extend_from_slice(project_channels);
    let Some(entries) = work.list(&dir) else { return Vec::new() };
    names_of_dirs(&entries)
        .into_iter()
        .filter(|name| !catalog::toolchain_is_referenced(name, &channels))
        .map(|name| {
            let path = dir.join(&name);
            let measure = work.measure(&path, false);
            Candidate::new(catalog::RUSTUP_OLD_TOOLCHAINS, &path, vec![path.clone()], &measure)
        })
        .collect()
}

/// Partes antigas de uma pasta: uma subpasta entra inteira quando tudo nela é anterior ao corte.
struct OldParts {
    entries: Vec<PathBuf>,
    measure: Measure,
    is_all_old: bool,
}

fn collect_old(work: &mut Work<'_>, dir: &Path, cutoff: i64, skip_memory: bool) -> OldParts {
    let mut parts = OldParts { entries: Vec::new(), measure: Measure::default(), is_all_old: true };
    let Some(children) = work.list(dir) else {
        parts.is_all_old = false;
        return parts;
    };
    for entry in children {
        let path = dir.join(&entry.name);
        if entry.is_link() || (skip_memory && entry.is_dir() && entry.name_is("memory")) {
            parts.is_all_old = false;
            continue;
        }
        if entry.is_dir() {
            let sub = collect_old(work, &path, cutoff, false);
            if sub.is_all_old && entry.modified_ms < cutoff {
                parts.entries.push(path);
            } else {
                parts.is_all_old = false;
                parts.entries.extend(sub.entries);
            }
            parts.measure.add(&sub.measure);
            continue;
        }
        if entry.modified_ms >= cutoff {
            parts.is_all_old = false;
            continue;
        }
        let measure = work.measure_entry(dir, &entry);
        if measure.protected_hit.is_some() {
            parts.is_all_old = false;
            continue;
        }
        parts.entries.push(path);
        parts.measure.add(&measure);
    }
    parts
}

pub fn codex_sessions(work: &mut Work<'_>, locations: &Locations) -> Option<Candidate> {
    let dir = locations.codex_home.join("sessions");
    if !is_real_dir(&dir) {
        return None;
    }
    let cutoff = work.now_ms - i64::from(AI_HISTORY_DAYS) * DAY_MS;
    let old = collect_old(work, &dir, cutoff, false);
    if old.entries.is_empty() {
        return None;
    }
    let mut candidate =
        Candidate::new(catalog::CODEX_SESSIONS, &dir, old.entries, &old.measure).with_label(i18n::t("scan.label.codex_sessions"));
    candidate.older_than_days = Some(AI_HISTORY_DAYS);
    Some(candidate)
}

/// Transcrições antigas do Claude Code, sem `memory\`, e as pastas `memory\` como item protegido.
pub fn claude_transcripts(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    let projects = locations.claude_home.join("projects");
    if !is_real_dir(&projects) {
        return Vec::new();
    }
    let cutoff = work.now_ms - i64::from(AI_HISTORY_DAYS) * DAY_MS;
    let mut transcripts = OldParts { entries: Vec::new(), measure: Measure::default(), is_all_old: true };
    let mut memories = Vec::new();
    let mut memory_total = Measure::default();
    let Some(project_dirs) = work.list(&projects) else { return Vec::new() };
    for entry in project_dirs.iter().filter(|e| e.is_dir() && !e.is_link()) {
        let project = projects.join(&entry.name);
        let memory = project.join("memory");
        let has_memory = is_real_dir(&memory);
        if has_memory {
            memory_total.add(&work.measure(&memory, false));
            memories.push(memory);
        }
        let old = collect_old(work, &project, cutoff, true);
        if old.is_all_old && !has_memory && entry.modified_ms < cutoff {
            transcripts.entries.push(project);
        } else {
            transcripts.entries.extend(old.entries);
        }
        transcripts.measure.add(&old.measure);
    }
    let mut candidates = Vec::new();
    if !transcripts.entries.is_empty() {
        let mut candidate = Candidate::new(catalog::CLAUDE_TRANSCRIPTS, &projects, transcripts.entries, &transcripts.measure)
            .with_label(i18n::t("scan.label.claude_transcripts"));
        candidate.older_than_days = Some(AI_HISTORY_DAYS);
        candidates.push(candidate);
    }
    if !memories.is_empty() {
        let display = projects.join("*").join("memory");
        let mut candidate = Candidate::new(PROTECTED_PATH, &display, memories, &memory_total);
        candidate.scan_protection = Some(i18n::t("scan.protection.claude_memory"));
        candidates.push(candidate);
    }
    candidates
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerDisk {
    pub path: String,
    pub size_bytes: u64,
}

/// `docker_data.vhdx` do Docker Desktop pela mesma descoberta da tela Docker: local configurado,
/// pasta da distro `docker-desktop` no registro e local padrão.
pub fn docker_disk(locations: &Locations) -> Option<DockerDisk> {
    let input = vhdx::DiscoveryInput {
        app_data: &locations.app_data,
        local_app_data: &locations.local_app_data,
        docker_distro_base: locations.docker_distro_base.as_deref(),
    };
    let found = vhdx::discover(&input)?;
    let meta = fs::metadata(&found.path).ok()?;
    Some(DockerDisk { path: found.path.display().to_string(), size_bytes: meta.len() })
}
