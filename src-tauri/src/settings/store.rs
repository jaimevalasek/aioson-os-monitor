//! Leitura do arquivo de configurações (`settings.json`) na pasta de dados do app.
//!
//! Campos ausentes recebem o padrão do PRD; valores fora da faixa (arquivo editado à mão) voltam
//! ao padrão com um aviso; um arquivo ilegível carrega os padrões e gera um aviso, sem sobrescrever
//! o original até o próximo salvar, que o guarda como `settings.json.bak`.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

use super::validate;
use crate::i18n::t;

/// Variável que troca a pasta de dados (usada pelos testes de runtime).
pub const DATA_DIR_ENV: &str = "AIOSON_OS_MONITOR_DATA_DIR";
const LEGACY_DATA_DIR_ENV: &str = "CLEAN_DEV_DATA_DIR";
pub const SETTINGS_FILE: &str = "settings.json";
pub const SETTINGS_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProvider {
    Claude,
    Codex,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub version: u32,
    pub warning_gb: f64,
    pub critical_gb: f64,
    pub read_interval_secs: u64,
    pub ai_provider: AiProvider,
    pub ai_fallback: bool,
    #[serde(default, deserialize_with = "crate::ai::selection::read_models")]
    pub ai_models: crate::ai::selection::Models,
    pub ai_timeout_secs: u64,
    pub quarantine_dir: String,
    pub quarantine_retention_days: u32,
    pub active_project_days: u32,
    pub scan_roots: Vec<String>,
    pub protected_paths: Vec<String>,
    pub start_with_windows: bool,
    pub theme: Theme,
    /// Idioma escolhido em Configurações; sem escolha (`None`), vale o idioma do Windows
    /// (RULE-app-i18n-01). Só o controle "Idioma" grava este campo (RULE-app-i18n-06).
    #[serde(deserialize_with = "lenient_language")]
    pub language: Option<String>,
}

/// RULE-app-i18n-08: um idioma de tipo errado no arquivo vira "sem escolha" sozinho, sem invalidar
/// as outras configurações; uma etiqueta que não existe mais é ignorada na resolução.
fn lenient_language<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value.as_str().map(str::trim).filter(|tag| !tag.is_empty()).map(str::to_string))
}

impl Default for Settings {
    // Padrões fixados no PRD (F10, AC-44).
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            warning_gb: 15.0,
            critical_gb: 5.0,
            read_interval_secs: 60,
            ai_provider: AiProvider::Claude,
            ai_fallback: true,
            ai_models: Default::default(),
            ai_timeout_secs: 120,
            quarantine_dir: r"D:\CleanDev\quarantine".to_string(),
            quarantine_retention_days: 7,
            active_project_days: 14,
            scan_roots: vec![r"C:\dev".to_string()],
            protected_paths: Vec::new(),
            start_with_windows: true,
            theme: Theme::Dark,
            language: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedSettings {
    pub settings: Settings,
    /// Mensagem para a tela quando o arquivo existe mas não pôde ser lido.
    pub warning: Option<String>,
}

/// Pasta de dados: aceita também a variável usada pelas versões anteriores.
pub fn resolve_data_dir(default_dir: PathBuf) -> PathBuf {
    data_dir_override().unwrap_or(default_dir)
}

/// A pasta de dados pedida pela variável de ambiente (testes e2e e smokes isolados), se houver.
pub fn data_dir_override() -> Option<PathBuf> {
    std::env::var_os(DATA_DIR_ENV)
        .filter(|dir| !dir.is_empty())
        .or_else(|| std::env::var_os(LEGACY_DATA_DIR_ENV).filter(|dir| !dir.is_empty()))
        .map(PathBuf::from)
}

pub fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join(SETTINGS_FILE)
}

/// Grava as configurações (arquivo temporário + troca, para nunca deixar um JSON pela metade).
/// Se o arquivo atual estava ilegível, ele é guardado antes como `settings.json.bak`.
pub fn save(data_dir: &Path, settings: &Settings, replaces_unreadable: bool) -> io::Result<()> {
    fs::create_dir_all(data_dir)?;
    let path = settings_path(data_dir);
    if replaces_unreadable && path.exists() {
        fs::copy(&path, data_dir.join(format!("{SETTINGS_FILE}.bak")))?;
    }
    let temp = data_dir.join(format!("{SETTINGS_FILE}.tmp"));
    fs::write(&temp, serde_json::to_string_pretty(settings).map_err(io::Error::other)?)?;
    fs::rename(&temp, &path)
}

/// Devolve ao padrão os campos fora da faixa e diz quais foram (os nomes da tela).
pub fn sanitize(settings: &mut Settings) -> Vec<String> {
    let defaults = Settings::default();
    let mut fixed = Vec::new();
    if validate::warning_error(settings.warning_gb).is_some()
        || validate::critical_error(settings.critical_gb, settings.warning_gb).is_some()
    {
        settings.warning_gb = defaults.warning_gb;
        settings.critical_gb = defaults.critical_gb;
        fixed.push(t("settings.load.field.thresholds"));
    }
    if validate::interval_error(settings.read_interval_secs).is_some() {
        settings.read_interval_secs = defaults.read_interval_secs;
        fixed.push(t("settings.load.field.interval"));
    }
    if validate::ai_timeout_error(settings.ai_timeout_secs).is_some() {
        settings.ai_timeout_secs = defaults.ai_timeout_secs;
        fixed.push(t("settings.load.field.ai_timeout"));
    }
    if validate::quarantine_dir_error(&settings.quarantine_dir, &settings.scan_roots).is_some() {
        settings.quarantine_dir = defaults.quarantine_dir;
        fixed.push(t("settings.load.field.quarantine_dir"));
    }
    if validate::days_error(settings.quarantine_retention_days).is_some() {
        settings.quarantine_retention_days = defaults.quarantine_retention_days;
        fixed.push(t("settings.load.field.retention"));
    }
    if validate::days_error(settings.active_project_days).is_some() {
        settings.active_project_days = defaults.active_project_days;
        fixed.push(t("settings.load.field.active_project"));
    }
    settings.version = SETTINGS_VERSION;
    fixed
}

pub fn load(data_dir: &Path) -> LoadedSettings {
    let path = settings_path(data_dir);
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Settings>(&text) {
            Ok(mut settings) => {
                let fixed = sanitize(&mut settings);
                let warning = (!fixed.is_empty())
                    .then(|| crate::i18n::t_with("settings.load.out_of_range", &[("fields", &fixed.join(", "))]));
                LoadedSettings { settings, warning }
            }
            Err(_) => LoadedSettings {
                settings: Settings::default(),
                warning: Some(t("settings.load.unreadable")),
            },
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            LoadedSettings { settings: Settings::default(), warning: None }
        }
        Err(_) => LoadedSettings {
            settings: Settings::default(),
            warning: Some(t("settings.load.unopenable")),
        },
    }
}

/// Marca do tour de primeira abertura (AC-47), na pasta de dados: sobrevive a reinstalar (AC-48) e
/// cada pasta de dados isolada começa sem ela.
const TOUR_FILE: &str = "tour.json";

pub fn tour_done(data_dir: &Path) -> bool {
    fs::read_to_string(data_dir.join(TOUR_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| value.get("done").and_then(serde_json::Value::as_bool))
        .unwrap_or(false)
}

pub fn mark_tour_done(data_dir: &Path) -> io::Result<()> {
    fs::create_dir_all(data_dir)?;
    fs::write(data_dir.join(TOUR_FILE), "{\"done\":true}")
}
