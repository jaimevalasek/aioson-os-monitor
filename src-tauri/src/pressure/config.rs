//! Configurações de pressão em `pressure.json`, separado do `settings.json` da feature irmã:
//! limiares (Padrões do PRD), interruptores e a lista "nunca tocar" do dono. As faixas e as
//! mensagens são as mesmas de `src/lib/pressure-settings.ts`: a tela valida ao sair do campo e ao
//! salvar, e o backend valida de novo antes de gravar (AC-PG-50, AC-PG-51, AC-PG-52).
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::classify::Thresholds;
use crate::i18n::{self, t, t_with};
use crate::scan::protect;
use crate::settings::validate::{FieldError, is_absolute_path};

pub const CONFIG_FILE: &str = "pressure.json";
pub const CONFIG_VERSION: u32 = 1;
pub const MEMORY_PCT: (u32, u32) = (50, 99);
pub const CPU_PCT: (u32, u32) = (50, 100);
pub const CPU_WINDOW_SECS: (u32, u32) = (10, 600);
pub const PAUSE_MAX_MINS: (u32, u32) = (1, 15);

/// Um item do "nunca tocar": um executável, uma pasta ou os dois (o que "Nunca tocar" guarda a
/// partir de uma árvore: "{executável} em {pasta}").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NeverTouchItem {
    pub exe: Option<String>,
    pub folder: Option<String>,
}

impl NeverTouchItem {
    /// Como a lista mostra: `node.exe`, `C:\dev\demo` ou `node.exe em C:\dev\demo`.
    pub fn label(&self) -> String {
        self.label_in(&i18n::active())
    }

    fn label_in(&self, tag: &str) -> String {
        match (&self.exe, &self.folder) {
            (Some(exe), Some(folder)) => {
                i18n::catalog().text(tag, "pressure_be.never_touch.exe_in_folder", None, &[("exe", exe), ("folder", folder)])
            }
            (Some(exe), None) => exe.clone(),
            (None, Some(folder)) => folder.clone(),
            (None, None) => String::new(),
        }
    }

    /// O rótulo que a tela devolveu, em qualquer idioma embutido: a tela pode ter mostrado a lista
    /// antes de uma troca de idioma (RULE-app-i18n-07).
    pub fn has_label(&self, label: &str) -> bool {
        i18n::languages().iter().any(|language| self.label_in(&language.tag).eq_ignore_ascii_case(label))
    }

    fn same_as(&self, other: &Self) -> bool {
        let exe = |item: &Self| item.exe.as_deref().map(str::to_lowercase);
        let folder = |item: &Self| item.folder.as_deref().map(protect::normalize);
        exe(self) == exe(other) && folder(self) == folder(other)
    }

    /// `.exe` casa pelo nome; pasta pelo cwd ou pelo caminho do executável; o par pelos dois.
    pub fn matches(&self, name: &str, exe_path: Option<&Path>, cwd: Option<&Path>) -> bool {
        let name_ok = self.exe.as_deref().is_none_or(|exe| exe.eq_ignore_ascii_case(name));
        let folder_ok = self.folder.as_deref().is_none_or(|folder| {
            let base = protect::normalize(folder);
            [cwd, exe_path]
                .into_iter()
                .flatten()
                .any(|path| protect::is_within(&protect::normalize(&path.to_string_lossy()), &base))
        });
        (self.exe.is_some() || self.folder.is_some()) && name_ok && folder_ok
    }
}

/// O conteúdo de `pressure.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PressureConfig {
    pub version: u32,
    pub attention_pct: u32,
    pub critical_pct: u32,
    pub emergency_pct: u32,
    pub cpu_saturated_pct: u32,
    pub cpu_window_secs: u32,
    pub pause_max_mins: u32,
    /// Compiladores e test runners do Play nascem em prioridade abaixo do normal.
    pub preventive_brake: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra_relief: Option<bool>,
    pub auto_clean: bool,
    pub ai_advisor: bool,
    pub never_touch: Vec<NeverTouchItem>,
}

impl Default for PressureConfig {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            attention_pct: 80,
            critical_pct: 90,
            emergency_pct: 95,
            cpu_saturated_pct: 90,
            cpu_window_secs: 60,
            pause_max_mins: 5,
            preventive_brake: true,
            extra_relief: None,
            auto_clean: true,
            ai_advisor: true,
            never_touch: Vec::new(),
        }
    }
}

impl PressureConfig {
    pub fn extra_enabled(&self) -> bool {
        self.extra_relief.unwrap_or(self.preventive_brake)
    }

    pub fn resolve_extra(&mut self) {
        self.extra_relief.get_or_insert(self.preventive_brake);
    }

    pub fn thresholds(&self) -> Thresholds {
        Thresholds {
            attention_pct: f64::from(self.attention_pct),
            critical_pct: f64::from(self.critical_pct),
            emergency_pct: f64::from(self.emergency_pct),
            cpu_saturated_pct: f64::from(self.cpu_saturated_pct),
            cpu_window_secs: u64::from(self.cpu_window_secs),
        }
    }

    /// O item do "nunca tocar" que protege esse processo, se houver.
    pub fn never_touch_for(&self, name: &str, exe_path: Option<&Path>, cwd: Option<&Path>) -> Option<&NeverTouchItem> {
        self.never_touch.iter().find(|item| item.matches(name, exe_path, cwd))
    }
}

/// Os campos que "Salvar" grava (os interruptores e a lista gravam na hora).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PressureDraft {
    pub attention_pct: u32,
    pub critical_pct: u32,
    pub emergency_pct: u32,
    pub cpu_saturated_pct: u32,
    pub cpu_window_secs: u32,
    pub pause_max_mins: u32,
}

impl PressureDraft {
    pub fn from_config(config: &PressureConfig) -> Self {
        Self {
            attention_pct: config.attention_pct,
            critical_pct: config.critical_pct,
            emergency_pct: config.emergency_pct,
            cpu_saturated_pct: config.cpu_saturated_pct,
            cpu_window_secs: config.cpu_window_secs,
            pause_max_mins: config.pause_max_mins,
        }
    }

    pub fn apply_to(&self, config: &mut PressureConfig) {
        config.attention_pct = self.attention_pct;
        config.critical_pct = self.critical_pct;
        config.emergency_pct = self.emergency_pct;
        config.cpu_saturated_pct = self.cpu_saturated_pct;
        config.cpu_window_secs = self.cpu_window_secs;
        config.pause_max_mins = self.pause_max_mins;
    }
}

fn out_of(value: u32, (min, max): (u32, u32)) -> bool {
    value < min || value > max
}

/// Todos os erros do formulário, com o campo como a tela o conhece; vazio quando pode gravar.
pub fn validate_draft(draft: &PressureDraft) -> Vec<FieldError> {
    let mut errors = Vec::new();
    let mut push = |field: &'static str, message: String| errors.push(FieldError { field, message });
    let (a, c, e) = (draft.attention_pct, draft.critical_pct, draft.emergency_pct);
    let memory_message = t_with("pressure_be.validate.number_range", &[("min", &MEMORY_PCT.0), ("max", &MEMORY_PCT.1)]);
    let a_bad = out_of(a, MEMORY_PCT);
    let c_bad = out_of(c, MEMORY_PCT);
    let e_bad = out_of(e, MEMORY_PCT);
    if a_bad {
        push("attentionPct", memory_message.clone());
    } else if !c_bad && a >= c {
        push("attentionPct", t_with("pressure_be.validate.attention_below_critical", &[("critical", &c)]));
    }
    if c_bad {
        push("criticalPct", memory_message.clone());
    }
    if e_bad {
        push("emergencyPct", memory_message);
    } else if !c_bad && c >= e {
        push("emergencyPct", t_with("pressure_be.validate.emergency_above_critical", &[("critical", &c)]));
    }
    if out_of(draft.cpu_saturated_pct, CPU_PCT) {
        push("cpuSaturatedPct", t_with("pressure_be.validate.number_range", &[("min", &CPU_PCT.0), ("max", &CPU_PCT.1)]));
    }
    if out_of(draft.cpu_window_secs, CPU_WINDOW_SECS) {
        push("cpuWindowSecs", t_with("pressure_be.validate.seconds_range", &[("min", &CPU_WINDOW_SECS.0), ("max", &CPU_WINDOW_SECS.1)]));
    }
    if out_of(draft.pause_max_mins, PAUSE_MAX_MINS) {
        push("pauseMaxMins", t_with("pressure_be.validate.minutes_range", &[("min", &PAUSE_MAX_MINS.0), ("max", &PAUSE_MAX_MINS.1)]));
    }
    errors
}

/// Chaves do catálogo: a mensagem é `t(CONST)`.
pub const NEVER_TOUCH_EMPTY: &str = "pressure_be.never_touch.empty";
pub const NEVER_TOUCH_FORMAT: &str = "pressure_be.never_touch.format";
pub const NEVER_TOUCH_DUPLICATE: &str = "pressure_be.never_touch.duplicate";

fn is_exe_name(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.len() > 4 && lower.ends_with(".exe") && !value.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
}

/// "Adicionar" em Configurações: um `.exe` ou uma pasta absoluta (a máscara de caminho já trocou
/// `/` por `\` e pôs a letra do drive em maiúscula).
pub fn parse_never_touch(input: &str) -> Result<NeverTouchItem, String> {
    let value = input.trim();
    if value.is_empty() {
        return Err(t(NEVER_TOUCH_EMPTY));
    }
    if is_exe_name(value) {
        return Ok(NeverTouchItem { exe: Some(value.to_string()), folder: None });
    }
    if is_absolute_path(value) {
        let folder = if value.len() > 3 { value.trim_end_matches('\\') } else { value };
        return Ok(NeverTouchItem { exe: None, folder: Some(folder.to_string()) });
    }
    Err(t(NEVER_TOUCH_FORMAT))
}

/// Acrescenta à lista, recusando o duplicado.
pub fn add_never_touch(config: &mut PressureConfig, item: NeverTouchItem) -> Result<(), String> {
    if config.never_touch.iter().any(|existing| existing.same_as(&item)) {
        return Err(t(NEVER_TOUCH_DUPLICATE));
    }
    config.never_touch.push(item);
    Ok(())
}

/// Tira da lista pelo rótulo; `false` se não estava.
pub fn remove_never_touch(config: &mut PressureConfig, label: &str) -> bool {
    let before = config.never_touch.len();
    config.never_touch.retain(|item| !item.has_label(label));
    config.never_touch.len() != before
}

pub fn config_path(data_dir: &Path) -> PathBuf {
    data_dir.join(CONFIG_FILE)
}

/// Configurações lidas e o aviso para a tela quando algo voltou ao padrão.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedConfig {
    pub config: PressureConfig,
    pub warning: Option<String>,
}

/// Devolve ao padrão os grupos fora da faixa e diz quais foram (chaves do catálogo).
pub fn sanitize(config: &mut PressureConfig) -> Vec<&'static str> {
    let defaults = PressureConfig::default();
    let errors = validate_draft(&PressureDraft::from_config(config));
    let mut fixed = Vec::new();
    if errors.iter().any(|e| matches!(e.field, "attentionPct" | "criticalPct" | "emergencyPct")) {
        config.attention_pct = defaults.attention_pct;
        config.critical_pct = defaults.critical_pct;
        config.emergency_pct = defaults.emergency_pct;
        fixed.push("pressure_be.sanitize.memory");
    }
    if errors.iter().any(|e| matches!(e.field, "cpuSaturatedPct" | "cpuWindowSecs")) {
        config.cpu_saturated_pct = defaults.cpu_saturated_pct;
        config.cpu_window_secs = defaults.cpu_window_secs;
        fixed.push("pressure_be.sanitize.cpu");
    }
    if errors.iter().any(|e| e.field == "pauseMaxMins") {
        config.pause_max_mins = defaults.pause_max_mins;
        fixed.push("pressure_be.sanitize.pause");
    }
    config.never_touch.retain(|item| item.exe.is_some() || item.folder.is_some());
    config.version = CONFIG_VERSION;
    fixed
}

/// Lê `pressure.json`; sem arquivo, os padrões. Um arquivo ilegível não é alterado.
pub fn load(data_dir: &Path) -> LoadedConfig {
    match fs::read_to_string(config_path(data_dir)) {
        Ok(text) => match serde_json::from_str::<PressureConfig>(&text) {
            Ok(mut config) => {
                let fixed = sanitize(&mut config);
                let warning = (!fixed.is_empty()).then(|| {
                    let groups: Vec<String> = fixed.iter().map(|key| t(key)).collect();
                    t_with("pressure_be.config.reset_warning", &[("groups", &groups.join(", "))])
                });
                LoadedConfig { config, warning }
            }
            Err(_) => LoadedConfig {
                config: PressureConfig::default(),
                warning: Some(t("pressure_be.config.unreadable")),
            },
        },
        Err(_) => LoadedConfig { config: PressureConfig::default(), warning: None },
    }
}

/// Grava por arquivo temporário e troca, para nunca deixar um JSON pela metade.
pub fn save(data_dir: &Path, config: &PressureConfig) -> io::Result<()> {
    fs::create_dir_all(data_dir)?;
    let temp = data_dir.join(format!("{CONFIG_FILE}.tmp"));
    fs::write(&temp, serde_json::to_string_pretty(config).map_err(io::Error::other)?)?;
    fs::rename(&temp, config_path(data_dir))
}
