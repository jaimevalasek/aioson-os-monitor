//! Catálogo ampliado pela pesquisa (AC-09, `researchs/windows-dev-junk-catalog-2026`): caches de
//! navegador, de editores e de apps WebView2, instaladores pendentes, versões antigas de CLIs e
//! extensões, pastas de ferramentas e os caches dos gerenciadores de pacotes, limpos pelo comando
//! oficial de cada um (RULE-10). Nunca entram dados reais (`User\History`, `globalStorage`,
//! `Backups`, `sessions`, `memories`, `*.sqlite`, `auth.json`).
use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};

use super::catalog::{Category, QUARANTINE_ACTION, RuleInfo};
use super::project::DAY_MS;
use super::walker::{DirEntry, Measure, is_real_dir};
use super::{Candidate, Locations, Work};

pub const BROWSER_DISK_CACHES: &str = "browser-disk-caches";
pub const VSCODE_FAMILY_CACHES: &str = "vscode-family-caches";
pub const ELECTRON_UPDATER_PENDING: &str = "electron-updater-pending";
pub const VSCODE_REMOTE_WSL_SERVER_TARBALLS: &str = "vscode-remote-wsl-server-tarballs";
pub const TAURI_WEBVIEW2_CACHES: &str = "tauri-webview2-caches";
pub const SQUIRREL_TEMP: &str = "squirrel-temp";
pub const CODEX_AUX: &str = "codex-aux";
pub const PACKAGE_MANAGER_CACHES: &str = "package-manager-caches";
pub const DEV_DOWNLOAD_CACHES: &str = "dev-download-caches";
pub const WINDOWS_CRASH_DUMPS: &str = "windows-crash-dumps";
pub const CLI_AGENT_OLD_VERSIONS: &str = "cli-agent-old-versions";
pub const JETBRAINS_SYSTEM_DIRS: &str = "jetbrains-system-dirs";
pub const USER_ROOT_TEMP_DIRS: &str = "user-root-temp-dirs";
pub const VSCODE_EXTENSION_OLD_VERSIONS: &str = "vscode-extension-old-versions";
pub const HUGGINGFACE_CACHE: &str = "huggingface-cache";

/// Pasta de dados deste app: o WebView2 dele está em uso enquanto o app roda.
const OWN_APP_DIR: &str = "com.cleandev.app";
/// Arquivos auxiliares do Codex mexidos há menos de um dia podem ser de uma sessão aberta.
const CODEX_AUX_MIN_DAYS: i64 = 1;

const fn regenerable(id: &'static str, label: &'static str, explanation: &'static str, regen_cost: &'static str) -> RuleInfo {
    RuleInfo { id, category: Category::Regenerable, source_key: id, source_label: label, explanation, regen_cost, action: "Apaga de vez.", via: None }
}

const fn uncertain(id: &'static str, label: &'static str, explanation: &'static str, regen_cost: &'static str) -> RuleInfo {
    RuleInfo { id, category: Category::Uncertain, source_key: id, source_label: label, explanation, regen_cost, action: QUARANTINE_ACTION, via: None }
}

pub const EXTENDED_RULES: &[RuleInfo] = &[
    regenerable(
        BROWSER_DISK_CACHES,
        "Cache dos navegadores",
        "Cache, Code Cache e GPUCache dos perfis de Chrome, Edge, Brave e Opera, e cache2 do Firefox. Histórico, senhas, cookies e abas ficam.",
        "As páginas carregam um pouco mais devagar na primeira visita. Com o navegador aberto, o item é pulado.",
    ),
    regenerable(
        VSCODE_FAMILY_CACHES,
        "Caches do VS Code e família",
        "Caches de Code, Cursor, Antigravity e Windsurf (Cache, Code Cache, GPUCache, CachedData, CachedExtensionVSIXs, logs, Crashpad). Histórico local, globalStorage e Backups nunca entram.",
        "O editor recria os caches ao abrir; a primeira abertura fica um pouco mais lenta.",
    ),
    regenerable(
        ELECTRON_UPDATER_PENDING,
        "Atualizações baixadas e não instaladas",
        "installer.exe e pending\\ deixados pelo atualizador de apps Electron em %LOCALAPPDATA%\\*-updater.",
        "O app baixa de novo a atualização quando precisar.",
    ),
    regenerable(
        VSCODE_REMOTE_WSL_SERVER_TARBALLS,
        "VS Code Server para WSL",
        "Pacotes do VS Code Server baixados para o WSL, um por versão do editor. O mais recente fica.",
        "O VS Code baixa de novo se abrir o WSL numa versão antiga do editor.",
    ),
    regenerable(
        TAURI_WEBVIEW2_CACHES,
        "Cache WebView2 de apps",
        "Cache, Code Cache e GPUCache do WebView2 de apps (EBWebView em %LOCALAPPDATA%). Dados e logins dos apps ficam.",
        "O app recria o cache ao abrir. Com o app aberto, o item é pulado.",
    ),
    regenerable(
        SQUIRREL_TEMP,
        "Temp do Squirrel",
        "Sobras de instalações e atualizações feitas pelo instalador Squirrel (%LOCALAPPDATA%\\SquirrelTemp).",
        "Nenhum.",
    ),
    regenerable(
        CODEX_AUX,
        "Temporários do Codex",
        "Pastas .tmp, tmp, cache e log do Codex e os logs do sandbox, sem mudança há mais de um dia. Sessões, memórias, imagens geradas, bancos e credenciais nunca entram.",
        "Nenhum. O Codex recria o que precisar.",
    ),
    RuleInfo {
        id: PACKAGE_MANAGER_CACHES,
        category: Category::Regenerable,
        source_key: PACKAGE_MANAGER_CACHES,
        source_label: "Caches de pacotes",
        explanation: "Cache de downloads do gerenciador de pacotes. A limpeza usa o comando oficial dele, sem apagar a pasta à mão.",
        regen_cost: "Os pacotes são baixados de novo na próxima instalação que pedir: alguns minutos, com rede.",
        action: "Roda o comando oficial da ferramenta.",
        via: Some("comando da ferramenta"),
    },
    regenerable(
        DEV_DOWNLOAD_CACHES,
        "Downloads de ferramentas de dev",
        "Downloads guardados por ferramentas de build e teste (node-gyp, pkg, Electron, Playwright para Go, Selenium, webdriver-manager).",
        "A ferramenta baixa de novo no próximo uso: segundos a poucos minutos, com rede.",
    ),
    regenerable(
        WINDOWS_CRASH_DUMPS,
        "Dumps de travamento",
        "Arquivos de despejo de memória que o Windows grava quando um app trava (%LOCALAPPDATA%\\CrashDumps).",
        "Nenhum. Só servem para investigar travamentos já ocorridos.",
    ),
    uncertain(
        CLI_AGENT_OLD_VERSIONS,
        "Versões antigas de CLIs de IA",
        "Versões do cursor-agent e releases do Codex que não são as ativas. A ativa fica.",
        "A CLI baixa de novo se você voltar para uma versão antiga.",
    ),
    uncertain(
        JETBRAINS_SYSTEM_DIRS,
        "Caches da JetBrains",
        "Pastas caches, index e log de uma IDE da JetBrains. Configurações e plugins ficam.",
        "A IDE reindexa os projetos na próxima abertura: alguns minutos.",
    ),
    uncertain(
        USER_ROOT_TEMP_DIRS,
        "Pastas temporárias na raiz do C:",
        "Conteúdo de C:\\tmp, C:\\temp e C:\\OneDriveTemp. Costuma ser sobra de scripts, mas pode ter algo seu.",
        "Não se regenera. Na quarentena, volta enquanto não expirar.",
    ),
    uncertain(
        VSCODE_EXTENSION_OLD_VERSIONS,
        "Extensões em versões antigas",
        "Pastas de extensão do VS Code e família que têm uma versão mais nova instalada e que o editor não usa mais.",
        "O editor baixa de novo se você voltar para a versão antiga.",
    ),
    uncertain(
        HUGGINGFACE_CACHE,
        "Modelos do Hugging Face",
        "Modelos e datasets baixados pelo Hugging Face (%USERPROFILE%\\.cache\\huggingface ou HF_HOME).",
        "O próximo uso baixa de novo o modelo: pode levar muito tempo e muitos GB de rede.",
    ),
];

/// Gerenciador de pacotes com o comando oficial de limpeza (RULE-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackageManager {
    pub key: &'static str,
    pub label: &'static str,
    pub program: &'static str,
    pub args: &'static [&'static str],
    /// Linha do comando, como o detalhe do item e o modal mostram.
    pub via: &'static str,
}

pub const PACKAGE_MANAGERS: &[PackageManager] = &[
    PackageManager { key: "npm", label: "npm", program: "npm", args: &["cache", "clean", "--force"], via: "npm cache clean --force" },
    PackageManager { key: "yarn", label: "Yarn", program: "yarn", args: &["cache", "clean"], via: "yarn cache clean" },
    PackageManager { key: "pip", label: "pip", program: "pip", args: &["cache", "purge"], via: "pip cache purge" },
    PackageManager { key: "uv", label: "uv", program: "uv", args: &["cache", "prune"], via: "uv cache prune" },
    PackageManager {
        key: "nuget",
        label: "NuGet",
        program: "dotnet",
        args: &["nuget", "locals", "all", "--clear"],
        via: "dotnet nuget locals all --clear",
    },
    PackageManager { key: "go", label: "Go", program: "go", args: &["clean", "-cache", "-modcache"], via: "go clean -cache -modcache" },
    PackageManager { key: "composer", label: "Composer", program: "composer", args: &["clear-cache"], via: "composer clear-cache" },
];

/// Regra deste catálogo. Decisão do dono (2026-12-08): estas regras ficam fora da limpeza
/// automática e saem só confirmadas na Revisão, porque são caches de programas que podem estar
/// abertos (navegador, editor, gerenciadores de pacote) e a RULE-06 só tira cache compartilhado
/// com a ferramenta fechada.
pub fn is_extended(rule: &str) -> bool {
    EXTENDED_RULES.iter().any(|info| info.id == rule)
}

/// Gerenciador cujo comando é `via` (o item guarda só a linha mostrada).
pub fn package_manager_by_via(via: &str) -> Option<&'static PackageManager> {
    PACKAGE_MANAGERS.iter().find(|pm| pm.via == via)
}

/// Locais do catálogo ampliado. Os padrões vêm das pastas do usuário; `apply_env` aplica as
/// variáveis que cada ferramenta lê para mudar o próprio cache.
#[derive(Debug, Clone)]
pub struct ExtendedLocations {
    /// Raiz do drive do Windows (onde ficam `tmp`, `temp` e `OneDriveTemp`).
    pub drive_root: PathBuf,
    pub huggingface: PathBuf,
    /// Pastas de cache por gerenciador (`PackageManager::key`); a primeira que existe dá o caminho do item.
    pub package_caches: Vec<(&'static str, Vec<PathBuf>)>,
    /// Ferramenta no PATH: o comando oficial só é oferecido quando ela existe.
    pub has_tool: fn(&str) -> bool,
}

fn always(_: &str) -> bool {
    true
}

/// Compara os locais; a função `has_tool` não entra (ponteiros de função não têm igualdade útil).
impl PartialEq for ExtendedLocations {
    fn eq(&self, other: &Self) -> bool {
        self.drive_root == other.drive_root && self.huggingface == other.huggingface && self.package_caches == other.package_caches
    }
}

impl ExtendedLocations {
    pub fn new(user_profile: &Path, local_app_data: &Path, windows_dir: &Path) -> Self {
        let local = |rel: &str| local_app_data.join(rel);
        Self {
            drive_root: windows_dir.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from(r"C:\")),
            huggingface: user_profile.join(r".cache\huggingface"),
            package_caches: vec![
                ("npm", vec![local(r"npm-cache\_cacache")]),
                ("yarn", vec![local(r"Yarn\Cache")]),
                ("pip", vec![local(r"pip\Cache")]),
                ("uv", vec![local(r"uv\cache")]),
                ("nuget", vec![user_profile.join(r".nuget\packages"), local(r"NuGet\v3-cache")]),
                ("go", vec![local("go-build"), user_profile.join(r"go\pkg\mod")]),
                ("composer", vec![local("Composer")]),
            ],
            has_tool: always,
        }
    }

    /// Variáveis que as ferramentas leem para mudar o cache, e o drive do Windows.
    pub fn apply_env(&mut self, var: &dyn Fn(&str) -> Option<PathBuf>, has_tool: fn(&str) -> bool) {
        self.has_tool = has_tool;
        if let Some(drive) = var("SystemDrive") {
            self.drive_root = PathBuf::from(format!("{}\\", drive.display()));
        }
        if let Some(dir) = var("HF_HOME") {
            self.huggingface = dir;
        }
        let gopath_mod = var("GOPATH")
            .and_then(|list| std::env::split_paths(&list).next())
            .map(|first| first.join(r"pkg\mod"));
        let overrides: [(&str, usize, Option<PathBuf>); 9] = [
            ("npm", 0, var("npm_config_cache").or_else(|| var("NPM_CONFIG_CACHE")).map(|d| d.join("_cacache"))),
            ("yarn", 0, var("YARN_CACHE_FOLDER")),
            ("pip", 0, var("PIP_CACHE_DIR")),
            ("uv", 0, var("UV_CACHE_DIR")),
            ("nuget", 0, var("NUGET_PACKAGES")),
            ("nuget", 1, var("NUGET_HTTP_CACHE_PATH")),
            ("go", 0, var("GOCACHE")),
            ("go", 1, var("GOMODCACHE").or(gopath_mod)),
            ("composer", 0, var("COMPOSER_CACHE_DIR")),
        ];
        for (key, index, dir) in overrides {
            if let (Some(dir), Some((_, dirs))) = (dir, self.package_caches.iter_mut().find(|(k, _)| *k == key)) {
                dirs[index] = dir;
            }
        }
    }

    /// Locais fora do AppData que uma raiz extra não pode conter (RULE-14).
    pub fn forbidden_root_dirs(&self, user_profile: &Path) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = TEMP_ROOT_NAMES.iter().map(|name| self.drive_root.join(name)).collect();
        dirs.push(self.huggingface.clone());
        dirs.extend(self.package_caches.iter().flat_map(|(_, d)| d.iter().cloned()));
        dirs.extend(PROFILE_DOWNLOAD_CACHES.iter().map(|rel| user_profile.join(rel)));
        dirs.push(user_profile.join("vscode-remote-wsl"));
        dirs
    }
}

const TEMP_ROOT_NAMES: &[&str] = &["tmp", "temp", "OneDriveTemp"];
const LOCAL_DOWNLOAD_CACHES: &[&str] = &[r"node-gyp\Cache", r"electron\Cache", "ms-playwright-go"];
const PROFILE_DOWNLOAD_CACHES: &[&str] = &[".pkg-cache", r".cache\selenium", ".wdm"];
/// Subpastas de cache de um perfil Chromium (navegadores e WebView2).
const CHROMIUM_CACHES: &[&str] = &["Cache", "Code Cache", "GPUCache"];
const EDITOR_CACHES: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    "DawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "CachedData",
    "CachedExtensionVSIXs",
    "logs",
    "Crashpad",
];
const EDITORS: &[&str] = &["Code", "Code - Insiders", "Cursor", "Antigravity", "Windsurf"];
const EDITOR_HOMES: &[&str] = &[".vscode", ".vscode-insiders", ".cursor", ".antigravity", ".windsurf"];
const CHROMIUM_BROWSERS: &[(&str, &str)] = &[
    ("Chrome", r"Google\Chrome\User Data"),
    ("Edge", r"Microsoft\Edge\User Data"),
    ("Brave", r"BraveSoftware\Brave-Browser\User Data"),
];
const OPERA_DIRS: &[(&str, &str)] = &[("Opera", r"Opera Software\Opera Stable"), ("Opera GX", r"Opera Software\Opera GX Stable")];
const JETBRAINS_SYSTEM: &[&str] = &["caches", "index", "log"];
const CODEX_AUX_DIRS: &[&str] = &[".tmp", "tmp", "cache", "log"];

/// Entradas escolhidas para um item e o tamanho somado delas.
#[derive(Default)]
struct Picks {
    paths: Vec<PathBuf>,
    total: Measure,
}

impl Picks {
    fn take(&mut self, work: &mut Work<'_>, parent: &Path, entry: &DirEntry) {
        let measure = work.measure_entry(parent, entry);
        self.paths.push(parent.join(&entry.name));
        self.total.add(&measure);
    }

    /// Cada filha nomeada de `parent` que existe como pasta real (ou arquivo, com `files`).
    fn take_named(&mut self, work: &mut Work<'_>, parent: &Path, names: &[&str], files: bool) {
        let Some(entries) = work.list(parent) else { return };
        for entry in entries.iter().filter(|e| !e.is_link() && (files || e.is_dir())) {
            if names.iter().any(|name| entry.name_is(name)) {
                self.take(work, parent, entry);
            }
        }
    }

    fn into_candidate(self, rule: &'static str, path: &Path, label: Option<String>) -> Option<Candidate> {
        if self.paths.is_empty() {
            return None;
        }
        let candidate = Candidate::new(rule, path, self.paths, &self.total);
        Some(match label {
            Some(label) => candidate.with_label(label),
            None => candidate,
        })
    }
}

fn real_subdirs(work: &mut Work<'_>, dir: &Path) -> Vec<DirEntry> {
    if !is_real_dir(dir) {
        return Vec::new();
    }
    work.list(dir).unwrap_or_default().into_iter().filter(|e| e.is_dir() && !e.is_link()).collect()
}

/// Um item com o conteúdo inteiro de `dir` (a pasta fica; só o que está dentro sai).
fn contents_of(work: &mut Work<'_>, rule: &'static str, dir: &Path, label: Option<String>) -> Option<Candidate> {
    if !is_real_dir(dir) {
        return None;
    }
    let mut picks = Picks::default();
    for entry in work.list(dir)?.iter().filter(|e| !e.is_link()) {
        picks.take(work, dir, entry);
    }
    picks.into_candidate(rule, dir, label)
}

/// Um item com a pasta inteira.
fn whole_dir(work: &mut Work<'_>, rule: &'static str, dir: &Path) -> Option<Candidate> {
    if !is_real_dir(dir) {
        return None;
    }
    let measure = work.measure(dir, false);
    Some(Candidate::new(rule, dir, vec![dir.to_path_buf()], &measure))
}

pub fn browser_disk_caches(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    let local = &locations.local_app_data;
    let mut candidates = Vec::new();
    for (name, rel) in CHROMIUM_BROWSERS {
        let user_data = local.join(rel);
        let mut picks = Picks::default();
        for profile in real_subdirs(work, &user_data) {
            picks.take_named(work, &user_data.join(&profile.name), CHROMIUM_CACHES, false);
        }
        candidates.extend(picks.into_candidate(BROWSER_DISK_CACHES, &user_data, Some(name.to_string())));
    }
    for (name, rel) in OPERA_DIRS {
        let profile = local.join(rel);
        let mut picks = Picks::default();
        if is_real_dir(&profile) {
            picks.take_named(work, &profile, CHROMIUM_CACHES, false);
        }
        candidates.extend(picks.into_candidate(BROWSER_DISK_CACHES, &profile, Some(name.to_string())));
    }
    let firefox = local.join(r"Mozilla\Firefox\Profiles");
    let mut picks = Picks::default();
    for profile in real_subdirs(work, &firefox) {
        picks.take_named(work, &firefox.join(&profile.name), &["cache2"], false);
    }
    candidates.extend(picks.into_candidate(BROWSER_DISK_CACHES, &firefox, Some("Firefox".to_string())));
    candidates
}

pub fn vscode_family_caches(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    EDITORS
        .iter()
        .filter_map(|editor| {
            let dir = locations.app_data.join(editor);
            if !is_real_dir(&dir) {
                return None;
            }
            let mut picks = Picks::default();
            picks.take_named(work, &dir, EDITOR_CACHES, false);
            picks.into_candidate(VSCODE_FAMILY_CACHES, &dir, Some(editor.to_string()))
        })
        .collect()
}

pub fn electron_updater_pending(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    let local = &locations.local_app_data;
    let mut candidates = Vec::new();
    for updater in real_subdirs(work, local) {
        let Some(name) = updater.name_str().filter(|n| n.to_ascii_lowercase().ends_with("-updater")) else { continue };
        let name = name.to_string();
        let dir = local.join(&updater.name);
        let mut picks = Picks::default();
        picks.take_named(work, &dir, &["installer.exe", "pending"], true);
        candidates.extend(picks.into_candidate(ELECTRON_UPDATER_PENDING, &dir, Some(name)));
    }
    candidates
}

/// Pastas `<commit>` de `vscode-remote-wsl\<canal>` com o pacote do servidor, menos a mais recente.
pub fn vscode_remote_wsl_server_tarballs(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    let base = locations.user_profile.join("vscode-remote-wsl");
    let mut candidates = Vec::new();
    for channel in real_subdirs(work, &base) {
        let dir = base.join(&channel.name);
        let mut commits: Vec<DirEntry> = real_subdirs(work, &dir)
            .into_iter()
            .filter(|commit| has_server_tarball(&dir.join(&commit.name)))
            .collect();
        commits.sort_by_key(|commit| std::cmp::Reverse(commit.modified_ms));
        let mut picks = Picks::default();
        for commit in commits.iter().skip(1) {
            picks.take(work, &dir, commit);
        }
        let label = format!("{} pacotes antigos; o mais recente fica", picks.paths.len());
        candidates.extend(picks.into_candidate(VSCODE_REMOTE_WSL_SERVER_TARBALLS, &dir, Some(label)));
    }
    candidates
}

fn has_server_tarball(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with("vscode-server") && name.ends_with(".tar.gz")
        })
    })
}

pub fn tauri_webview2_caches(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    let local = &locations.local_app_data;
    let mut candidates = Vec::new();
    for app in real_subdirs(work, local) {
        if app.name_is(OWN_APP_DIR) {
            continue;
        }
        let webview = local.join(&app.name).join("EBWebView");
        if !is_real_dir(&webview) {
            continue;
        }
        let mut picks = Picks::default();
        for profile in real_subdirs(work, &webview) {
            picks.take_named(work, &webview.join(&profile.name), CHROMIUM_CACHES, false);
        }
        let label = app.name_str().map(str::to_string);
        candidates.extend(picks.into_candidate(TAURI_WEBVIEW2_CACHES, &webview, label));
    }
    candidates
}

pub fn squirrel_temp(work: &mut Work<'_>, locations: &Locations) -> Option<Candidate> {
    contents_of(work, SQUIRREL_TEMP, &locations.local_app_data.join("SquirrelTemp"), None)
}

pub fn windows_crash_dumps(work: &mut Work<'_>, locations: &Locations) -> Option<Candidate> {
    contents_of(work, WINDOWS_CRASH_DUMPS, &locations.local_app_data.join("CrashDumps"), None)
}

/// Conteúdo antigo das pastas auxiliares do Codex e os logs do sandbox (`sandbox.*.log`).
pub fn codex_aux(work: &mut Work<'_>, locations: &Locations) -> Option<Candidate> {
    let home = &locations.codex_home;
    if !is_real_dir(home) {
        return None;
    }
    let cutoff = work.now_ms - CODEX_AUX_MIN_DAYS * DAY_MS;
    let mut picks = Picks::default();
    let mut take_old = |work: &mut Work<'_>, dir: &Path, filter: &dyn Fn(&DirEntry) -> bool| {
        for entry in work.list(dir).unwrap_or_default().iter().filter(|e| !e.is_link() && filter(e)) {
            let measure = work.measure_entry(dir, entry);
            let newest = measure.newest_ms.unwrap_or(entry.modified_ms).max(entry.modified_ms);
            if newest < cutoff && measure.protected_hit.is_none() {
                picks.paths.push(dir.join(&entry.name));
                picks.total.add(&measure);
            }
        }
    };
    for name in CODEX_AUX_DIRS {
        let dir = home.join(name);
        if is_real_dir(&dir) {
            take_old(work, &dir, &|_| true);
        }
    }
    let is_sandbox_log = |e: &DirEntry| {
        !e.is_dir() && e.name_str().is_some_and(|n| n.starts_with("sandbox.") && n.ends_with(".log"))
    };
    take_old(work, home, &is_sandbox_log);
    let sandbox = home.join(".sandbox");
    if is_real_dir(&sandbox) {
        take_old(work, &sandbox, &is_sandbox_log);
    }
    picks.into_candidate(CODEX_AUX, home, Some("sem mudança há mais de um dia".to_string()))
}

/// Um item por gerenciador instalado, limpo pelo comando dele (RULE-10).
pub fn package_manager_caches(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    let extended = &locations.extended;
    let mut candidates = Vec::new();
    for (key, dirs) in &extended.package_caches {
        let Some(pm) = PACKAGE_MANAGERS.iter().find(|pm| pm.key == *key) else { continue };
        let existing: Vec<&PathBuf> = dirs.iter().filter(|dir| is_real_dir(dir)).collect();
        if existing.is_empty() || !(extended.has_tool)(pm.program) {
            continue;
        }
        let mut total = Measure::default();
        for dir in &existing {
            total.add(&work.measure(dir, false));
        }
        let entries = existing.iter().map(|dir| (*dir).clone()).collect();
        let mut candidate = Candidate::new(PACKAGE_MANAGER_CACHES, existing[0], entries, &total).with_label(pm.label.to_string());
        candidate.via = Some(pm.via);
        candidates.push(candidate);
    }
    candidates
}

pub fn dev_download_caches(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    let local = LOCAL_DOWNLOAD_CACHES.iter().map(|rel| locations.local_app_data.join(rel));
    let profile = PROFILE_DOWNLOAD_CACHES.iter().map(|rel| locations.user_profile.join(rel));
    local.chain(profile).filter_map(|dir| whole_dir(work, DEV_DOWNLOAD_CACHES, &dir)).collect()
}

/// Versões do `cursor-agent` além da mais nova e releases do Codex que não são a `current`.
pub fn cli_agent_old_versions(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    let versions = locations.local_app_data.join(r"cursor-agent\versions");
    let mut names: Vec<DirEntry> = real_subdirs(work, &versions);
    names.sort_by(|a, b| b.name.cmp(&a.name));
    let mut picks = Picks::default();
    for old in names.iter().skip(1) {
        picks.take(work, &versions, old);
    }
    candidates.extend(picks.into_candidate(CLI_AGENT_OLD_VERSIONS, &versions, Some("cursor-agent".to_string())));

    let packages = locations.codex_home.join("packages");
    for package in real_subdirs(work, &packages) {
        let dir = packages.join(&package.name);
        let Some(current) = fs::read_link(dir.join("current")).ok().and_then(|t| t.file_name().map(|n| n.to_owned())) else {
            continue;
        };
        let releases = dir.join("releases");
        let mut picks = Picks::default();
        for release in real_subdirs(work, &releases).iter().filter(|r| r.name != current) {
            picks.take(work, &releases, release);
        }
        let label = format!("Codex {}", package.name.to_string_lossy());
        candidates.extend(picks.into_candidate(CLI_AGENT_OLD_VERSIONS, &releases, Some(label)));
    }
    candidates
}

/// `<Produto><versão>` da JetBrains (`PhpStorm2025.1`): termina em dígito depois de um ano.
fn is_jetbrains_product_dir(name: &str) -> bool {
    let digits = name.find(|c: char| c.is_ascii_digit());
    digits.is_some_and(|at| at > 0 && name.ends_with(|c: char| c.is_ascii_digit()) && name[at..].contains('.'))
}

pub fn jetbrains_system_dirs(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    let base = locations.local_app_data.join("JetBrains");
    let mut candidates = Vec::new();
    for product in real_subdirs(work, &base) {
        let Some(name) = product.name_str().filter(|n| is_jetbrains_product_dir(n)).map(str::to_string) else { continue };
        let dir = base.join(&product.name);
        let mut picks = Picks::default();
        picks.take_named(work, &dir, JETBRAINS_SYSTEM, false);
        candidates.extend(picks.into_candidate(JETBRAINS_SYSTEM_DIRS, &dir, Some(name)));
    }
    candidates
}

pub fn user_root_temp_dirs(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    TEMP_ROOT_NAMES
        .iter()
        .filter_map(|name| contents_of(work, USER_ROOT_TEMP_DIRS, &locations.extended.drive_root.join(name), None))
        .collect()
}

pub fn huggingface_cache(work: &mut Work<'_>, locations: &Locations) -> Option<Candidate> {
    contents_of(work, HUGGINGFACE_CACHE, &locations.extended.huggingface, None)
}

/// Pasta de extensão `publisher.nome-1.2.3[-plataforma]`: (id, versão).
pub fn parse_extension_dir(name: &str) -> Option<(String, Vec<u64>)> {
    let parts: Vec<&str> = name.split('-').collect();
    let at = parts.iter().skip(1).position(|p| p.starts_with(|c: char| c.is_ascii_digit()) && p.contains('.'))? + 1;
    let id = parts[..at].join("-").to_ascii_lowercase();
    let version = parts[at].split('.').map(|n| n.parse::<u64>().ok()).collect::<Option<Vec<u64>>>()?;
    id.contains('.').then_some((id, version))
}

/// Pastas de extensão com uma versão mais nova do mesmo id e fora do `extensions.json` do editor.
pub fn extension_old_versions(names: &[String], in_use: &[String]) -> Vec<String> {
    let parsed: Vec<(&String, String, Vec<u64>)> =
        names.iter().filter_map(|name| parse_extension_dir(name).map(|(id, v)| (name, id, v))).collect();
    let mut old: Vec<String> = parsed
        .iter()
        .filter(|(name, id, version)| {
            !in_use.iter().any(|used| used.eq_ignore_ascii_case(name))
                && parsed.iter().any(|(_, other, newer)| other == id && newer.cmp(version) == Ordering::Greater)
        })
        .map(|(name, _, _)| (*name).clone())
        .collect();
    old.sort();
    old
}

/// `relativeLocation` de cada extensão registrada no `extensions.json` do editor.
fn extensions_in_use(dir: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(dir.join("extensions.json")) else { return Vec::new() };
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    items
        .iter()
        .filter_map(|item| item.get("relativeLocation").and_then(|v| v.as_str()).map(str::to_string))
        .collect()
}

pub fn vscode_extension_old_versions(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    for home in EDITOR_HOMES {
        let dir = locations.user_profile.join(home).join("extensions");
        let entries = real_subdirs(work, &dir);
        let names: Vec<String> = entries.iter().filter_map(|e| e.name_str().map(str::to_string)).collect();
        let old = extension_old_versions(&names, &extensions_in_use(&dir));
        let mut picks = Picks::default();
        for entry in entries.iter().filter(|e| e.name_str().is_some_and(|n| old.iter().any(|o| o == n))) {
            picks.take(work, &dir, entry);
        }
        candidates.extend(picks.into_candidate(VSCODE_EXTENSION_OLD_VERSIONS, &dir, Some(home.to_string())));
    }
    candidates
}

/// Todos os coletores do catálogo ampliado, na ordem em que a varredura os chama.
pub fn collect(work: &mut Work<'_>, locations: &Locations) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    candidates.extend(browser_disk_caches(work, locations));
    candidates.extend(vscode_family_caches(work, locations));
    candidates.extend(electron_updater_pending(work, locations));
    candidates.extend(vscode_remote_wsl_server_tarballs(work, locations));
    candidates.extend(tauri_webview2_caches(work, locations));
    candidates.extend(squirrel_temp(work, locations));
    candidates.extend(codex_aux(work, locations));
    candidates.extend(package_manager_caches(work, locations));
    candidates.extend(dev_download_caches(work, locations));
    candidates.extend(windows_crash_dumps(work, locations));
    candidates.extend(cli_agent_old_versions(work, locations));
    candidates.extend(jetbrains_system_dirs(work, locations));
    candidates.extend(user_root_temp_dirs(work, locations));
    candidates.extend(vscode_extension_old_versions(work, locations));
    candidates.extend(huggingface_cache(work, locations));
    candidates
}
