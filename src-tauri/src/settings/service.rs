//! Configurações no app: a tela lê e grava por aqui, e cada mudança passa a valer na hora
//! (limites e intervalo no monitor, proteção na lista mostrada, destino para os lotes novos).
use std::fs;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::autostart;
use super::validate::{self, FieldError, SettingsDraft};
use super::{Settings, Theme};
use crate::app_state::AppState;
use crate::monitor::{self, disk};
use crate::quarantine::service as quarantine_service;
use crate::scan::service as scan_service;
use crate::scan::{Locations, protect, validate_roots};

pub const UPDATED_EVENT: &str = "settings-updated";
/// A raiz padrão aparece como "padrão" e não sai do escopo.
pub const DEFAULT_ROOT: &str = r"C:\dev";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinProtection {
    pub path: &'static str,
    pub why: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub settings: Settings,
    /// Aviso quando o arquivo de configurações não pôde ser lido ou tinha valores fora da faixa.
    pub warning: Option<String>,
    pub data_dir: String,
    /// Valores de "Voltar aos padrões".
    pub defaults: Settings,
    pub default_root: &'static str,
    pub builtin_protections: Vec<BuiltinProtection>,
}

/// Recusa do "Salvar configurações": a mensagem geral e o erro de cada campo.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveError {
    pub message: String,
    pub fields: Vec<FieldError>,
}

impl SaveError {
    fn general(message: String) -> Self {
        Self { message, fields: Vec::new() }
    }
}

pub fn view(state: &AppState) -> SettingsView {
    let loaded = state.loaded_settings();
    SettingsView {
        settings: loaded.settings,
        warning: loaded.warning,
        data_dir: state.data_dir().display().to_string(),
        defaults: Settings::default(),
        default_root: DEFAULT_ROOT,
        builtin_protections: protect::BUILTIN_PROTECTIONS
            .iter()
            .map(|&(path, why)| BuiltinProtection { path, why })
            .collect(),
    }
}

/// Avisa as janelas (o tema vale também no popover da bandeja).
pub fn emit_updated(app: &AppHandle) -> SettingsView {
    let view = view(&app.state::<AppState>());
    let _ = app.emit(UPDATED_EVENT, &view);
    view
}

fn drive_unavailable(path: &str) -> String {
    let drive = path.get(..2).unwrap_or(path);
    format!("O {drive} não está acessível agora. Conecte o drive ou escolha outro caminho.")
}

/// Ao sair do campo da quarentena: o drive existe e quanto tem livre (a pasta só é criada ao salvar).
pub fn check_quarantine_dir(state: &AppState, path: &str) -> Result<u64, String> {
    let path = path.trim();
    if let Some(message) = validate::quarantine_dir_error(path, &state.settings().scan_roots) {
        return Err(message);
    }
    disk::read_space(&path[..3]).map(|space| space.free_bytes).map_err(|_| drive_unavailable(path))
}

/// "Salvar configurações" (AC-45): valida de novo, cria a pasta da quarentena, grava e aplica.
pub fn save(app: &AppHandle, draft: &SettingsDraft) -> Result<SettingsView, SaveError> {
    let state = app.state::<AppState>();
    let current = state.settings();
    let fields = validate::validate_draft(draft, &current.scan_roots);
    if !fields.is_empty() {
        return Err(SaveError { message: "Corrija os campos marcados.".to_string(), fields });
    }
    let quarantine_dir = draft.quarantine_dir.trim();
    if fs::create_dir_all(quarantine_dir).is_err() {
        let message = drive_unavailable(quarantine_dir);
        return Err(SaveError { message: message.clone(), fields: vec![FieldError { field: "quarantineDir", message }] });
    }
    let saved = state.update_settings(|settings| draft.apply_to(settings)).map_err(SaveError::general)?;
    let thresholds_changed = saved.warning_gb != current.warning_gb || saved.critical_gb != current.critical_gb;
    if saved.quarantine_dir != current.quarantine_dir {
        // Lotes novos vão para o destino novo; os itens antigos ficam onde estão (RULE-16).
        quarantine_service::start(app);
        quarantine_service::emit_updated(app);
    }
    monitor::apply_settings(app, thresholds_changed);
    let view = emit_updated(app);
    if saved.start_with_windows != current.start_with_windows {
        // O valor já está gravado; se o registro recusar, o próximo início do app tenta de novo.
        autostart::sync(app, saved.start_with_windows)
            .map_err(|err| SaveError::general(format!("Configurações salvas. {err}")))?;
    }
    Ok(view)
}

/// Tema (tinta ou porcelana): vale e grava na hora.
pub fn set_theme(app: &AppHandle, theme: Theme) -> Result<SettingsView, String> {
    app.state::<AppState>().update_settings(|settings| settings.theme = theme)?;
    Ok(emit_updated(app))
}

/// "Adicionar" raiz (AC-46): pasta existente dentro da RULE-14, sem repetir uma raiz.
pub fn add_scan_root(app: &AppHandle, path: &str) -> Result<SettingsView, String> {
    let path = path.trim().trim_end_matches('\\').to_string();
    if let Some(message) = validate::root_format_error(&path) {
        return Err(message);
    }
    let state = app.state::<AppState>();
    let mut roots = state.settings().scan_roots;
    let normalized = protect::normalize(&path);
    if roots.iter().any(|root| protect::normalize(root) == normalized) {
        return Err("Esta raiz já está no escopo.".to_string());
    }
    let locations = Locations::from_env().map_err(|err| format!("Não foi possível localizar as pastas do usuário ({err})."))?;
    roots.push(path.clone());
    let (_, refused) = validate_roots(&roots, &locations);
    if let Some(refusal) = refused.iter().find(|r| protect::normalize(&r.path) == normalized) {
        let reason = refusal.reason.clone();
        let mut chars = reason.chars();
        let first = chars.next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
        return Err(format!("{first}{}.", chars.as_str()));
    }
    state.update_settings(|settings| settings.scan_roots = roots)?;
    Ok(emit_updated(app))
}

/// "Remover" raiz: a raiz padrão fica.
pub fn remove_scan_root(app: &AppHandle, path: &str) -> Result<SettingsView, String> {
    let normalized = protect::normalize(path);
    if normalized == protect::normalize(DEFAULT_ROOT) {
        return Err("A raiz padrão fica no escopo.".to_string());
    }
    app.state::<AppState>()
        .update_settings(|settings| settings.scan_roots.retain(|root| protect::normalize(root) != normalized))?;
    Ok(emit_updated(app))
}

/// A proteção mudou: a lista mostrada acompanha na hora.
fn reapply_protection(app: &AppHandle, protected_paths: &[String]) {
    let state = app.state::<AppState>();
    state.reapply_protection(protected_paths);
    let _ = app.emit(scan_service::UPDATED_EVENT, state.scan_snapshot());
}

/// "Proteger" (AC-46): pasta ou padrão com curinga.
pub fn add_protected_path(app: &AppHandle, path: &str) -> Result<SettingsView, String> {
    let path = path.trim().to_string();
    if let Some(message) = validate::protected_path_error(&path) {
        return Err(message);
    }
    let state = app.state::<AppState>();
    let normalized = protect::normalize(&path);
    if state.settings().protected_paths.iter().any(|p| protect::normalize(p) == normalized) {
        return Err("Este caminho já está protegido.".to_string());
    }
    let saved = state.update_settings(|settings| settings.protected_paths.push(path))?;
    reapply_protection(app, &saved.protected_paths);
    Ok(emit_updated(app))
}

/// "Remover proteção" confirmado no modal (AC-46, AC-56). As embutidas não estão nesta lista.
pub fn remove_protected_path(app: &AppHandle, path: &str) -> Result<SettingsView, String> {
    let normalized = protect::normalize(path);
    let state = app.state::<AppState>();
    if !state.settings().protected_paths.iter().any(|p| protect::normalize(p) == normalized) {
        return Err("Este caminho não está nos seus caminhos protegidos.".to_string());
    }
    let saved = state.update_settings(|settings| settings.protected_paths.retain(|p| protect::normalize(p) != normalized))?;
    reapply_protection(app, &saved.protected_paths);
    Ok(emit_updated(app))
}
