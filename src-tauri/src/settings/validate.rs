//! Faixas e formatos das configurações (AC-44, AC-46, RULE-12, RULE-14). As mesmas regras e
//! mensagens estão em `src/lib/settings-validation.ts`: a tela valida ao sair do campo e ao salvar,
//! e o backend valida de novo antes de gravar.
use serde::{Deserialize, Serialize};

use super::{AiProvider, Settings};
use crate::i18n::{t, t_with, threshold};
use crate::scan::protect;

pub const WARNING_MIN_GB: f64 = 1.0;
pub const WARNING_MAX_GB: f64 = 200.0;
pub const CRITICAL_MIN_GB: f64 = 0.5;
pub const INTERVAL_SECS: (u64, u64) = (10, 3600);
pub const AI_TIMEOUT_SECS: (u64, u64) = (30, 600);
pub const DAYS: (u32, u32) = (1, 90);

/// Campos do formulário que "Salvar configurações" grava (as listas e o tema gravam na hora).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDraft {
    pub warning_gb: f64,
    pub critical_gb: f64,
    pub read_interval_secs: u64,
    pub ai_provider: AiProvider,
    pub ai_fallback: bool,
    pub ai_models: crate::ai::selection::Models,
    pub ai_timeout_secs: u64,
    pub quarantine_dir: String,
    pub quarantine_retention_days: u32,
    pub active_project_days: u32,
    pub start_with_windows: bool,
}

impl SettingsDraft {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            warning_gb: settings.warning_gb,
            critical_gb: settings.critical_gb,
            read_interval_secs: settings.read_interval_secs,
            ai_provider: settings.ai_provider,
            ai_fallback: settings.ai_fallback,
            ai_models: settings.ai_models.clone(),
            ai_timeout_secs: settings.ai_timeout_secs,
            quarantine_dir: settings.quarantine_dir.clone(),
            quarantine_retention_days: settings.quarantine_retention_days,
            active_project_days: settings.active_project_days,
            start_with_windows: settings.start_with_windows,
        }
    }

    pub fn model_errors(&self, current: &Settings, catalog: &crate::ai::catalog::CatalogState) -> Vec<FieldError> {
        let mut errors = Vec::new();
        for (provider, field) in [(AiProvider::Claude, "claudeModel"), (AiProvider::Codex, "codexModel")] {
            let choice = self.ai_models.get(provider);
            if choice != current.ai_models.get(provider) && !choice.usable(provider, catalog, true) {
                errors.push(field_error(field, t_with("settings.ai.invalid_pair", &[("name", &crate::ai::provider_name(provider))])));
            }
        }
        errors
    }

    pub fn apply_to(&self, settings: &mut Settings) {
        settings.warning_gb = self.warning_gb;
        settings.critical_gb = self.critical_gb;
        settings.read_interval_secs = self.read_interval_secs;
        settings.ai_provider = self.ai_provider;
        settings.ai_fallback = self.ai_fallback;
        settings.ai_models = self.ai_models.clone();
        settings.ai_timeout_secs = self.ai_timeout_secs;
        settings.quarantine_dir = self.quarantine_dir.trim().to_string();
        settings.quarantine_retention_days = self.quarantine_retention_days;
        settings.active_project_days = self.active_project_days;
        settings.start_with_windows = self.start_with_windows;
    }
}

/// Erro de um campo, com o nome do campo como a tela o conhece.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldError {
    pub field: &'static str,
    pub message: String,
}

fn field_error(field: &'static str, message: impl Into<String>) -> FieldError {
    FieldError { field, message: message.into() }
}

/// No máximo uma casa decimal (a máscara aceita "12,5", não "12,55").
fn has_one_decimal_at_most(value: f64) -> bool {
    value.is_finite() && ((value * 10.0).round() - value * 10.0).abs() < 1e-9
}

pub fn warning_error(warning_gb: f64) -> Option<String> {
    if !has_one_decimal_at_most(warning_gb) {
        return Some(t("settings.validation.warning_format"));
    }
    (!(WARNING_MIN_GB..=WARNING_MAX_GB).contains(&warning_gb))
        .then(|| t("settings.validation.warning_range"))
}

/// RULE-12: o crítico fica abaixo do aviso.
pub fn critical_error(critical_gb: f64, warning_gb: f64) -> Option<String> {
    if !has_one_decimal_at_most(critical_gb) {
        return Some(t("settings.validation.critical_format"));
    }
    if critical_gb < CRITICAL_MIN_GB {
        return Some(t("settings.validation.critical_min"));
    }
    (critical_gb >= warning_gb).then(|| {
        t_with(
            "settings.validation.critical_below_warning",
            &[("critical", &threshold(critical_gb)), ("warning", &threshold(warning_gb))],
        )
    })
}

fn range_error<T: PartialOrd>(value: T, (min, max): (T, T), key: &str) -> Option<String> {
    (value < min || value > max).then(|| t(key))
}

pub fn interval_error(secs: u64) -> Option<String> {
    range_error(secs, INTERVAL_SECS, "settings.validation.interval_range")
}

pub fn ai_timeout_error(secs: u64) -> Option<String> {
    range_error(secs, AI_TIMEOUT_SECS, "settings.validation.ai_timeout_range")
}

pub fn days_error(days: u32) -> Option<String> {
    range_error(days, DAYS, "settings.validation.days_range")
}

const FORBIDDEN_PATH_CHARS: &[char] = &['<', '>', ':', '"', '|', '?', '*'];

/// Caminho absoluto do Windows: letra maiúscula, `:\` e nenhum caractere proibido depois.
pub fn is_absolute_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_uppercase()
        && &path[1..3] == ":\\"
        && !path[3..].contains(FORBIDDEN_PATH_CHARS)
}

/// Destino da quarentena: absoluto, fora do C: e fora das raízes da varredura (AC-44).
pub fn quarantine_dir_error(path: &str, roots: &[String]) -> Option<String> {
    let path = path.trim();
    if !is_absolute_path(path) {
        return Some(t("settings.validation.quarantine_absolute"));
    }
    if path.starts_with("C:") {
        return Some(t("settings.validation.quarantine_on_c"));
    }
    let normalized = protect::normalize(path);
    roots
        .iter()
        .map(|root| protect::normalize(root))
        .any(|root| protect::is_within(&normalized, &root) || protect::is_within(&root, &normalized))
        .then(|| t("settings.validation.quarantine_in_root"))
}

/// Formato de uma raiz extra; as regras de lugar (RULE-14) vêm da varredura.
pub fn root_format_error(path: &str) -> Option<String> {
    (!is_absolute_path(path.trim())).then(|| t("settings.validation.root_absolute"))
}

/// Caminho protegido: absoluto, começando por `%VAR%\` ou por `**\`; `*` só como curinga.
pub fn protected_path_error(path: &str) -> Option<String> {
    let path = path.trim();
    let rest = if path.len() >= 3 && path.as_bytes()[0].is_ascii_uppercase() && &path[1..3] == ":\\" {
        Some(&path[3..])
    } else if let Some(after) = path.strip_prefix("**\\") {
        Some(after)
    } else if let Some(after) = path.strip_prefix('%') {
        after
            .split_once("%\\")
            .filter(|(name, _)| !name.is_empty() && name.chars().all(|c| c.is_ascii_uppercase() || c == '_'))
            .map(|(_, rest)| rest)
    } else {
        None
    };
    let is_valid = rest.is_some_and(|rest| !rest.is_empty() && !rest.contains(['<', '>', ':', '"', '|', '?']));
    if !is_valid {
        return Some(t("settings.validation.protected_format"));
    }
    if protect::expand_vars(path).is_none() {
        let name = path.trim_start_matches('%').split('%').next().unwrap_or_default();
        return Some(t_with("settings.validation.protected_unknown_var", &[("name", &name)]));
    }
    None
}

/// Todos os erros do formulário; vazio quando ele pode ser gravado.
pub fn validate_draft(draft: &SettingsDraft, roots: &[String]) -> Vec<FieldError> {
    let checks = [
        ("warningGb", warning_error(draft.warning_gb)),
        ("criticalGb", critical_error(draft.critical_gb, draft.warning_gb)),
        ("readIntervalSecs", interval_error(draft.read_interval_secs)),
        ("aiTimeoutSecs", ai_timeout_error(draft.ai_timeout_secs)),
        ("quarantineDir", quarantine_dir_error(&draft.quarantine_dir, roots)),
        ("quarantineRetentionDays", days_error(draft.quarantine_retention_days)),
        ("activeProjectDays", days_error(draft.active_project_days)),
    ];
    checks
        .into_iter()
        .filter_map(|(field, error)| error.map(|message| field_error(field, message)))
        .collect()
}
