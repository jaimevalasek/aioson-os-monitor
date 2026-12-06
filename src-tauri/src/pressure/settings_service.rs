//! Configurações de pressão para a tela `/settings/pressure` (AC-PG-50 a AC-PG-52): o que a tela
//! mostra, "Salvar" com a validação de novo no domínio, os interruptores do freio preventivo e da IA
//! conselheira, que valem na hora, e a lista "nunca tocar". Cada mudança grava `pressure.json` e
//! acorda o laço.
use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::config::{self, NeverTouchItem, PressureConfig, PressureDraft};
use super::service::{self, PressureState};
use crate::ai;
use crate::app_state::AppState;
use crate::settings::AiProvider;
use crate::settings::service::SaveError;

/// Um item embutido do "nunca tocar": sem "Remover".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinNeverTouch {
    pub label: &'static str,
    pub why: &'static str,
}

/// O que é protegido por padrão (as árvores do Play, dos bancos e das CLIs já vêm com o motivo).
pub const BUILTIN_NEVER_TOUCH: &[BuiltinNeverTouch] = &[
    BuiltinNeverTouch { label: "aioson-play.exe e WebViews do Play", why: "embutido" },
    BuiltinNeverTouch { label: "Aioson OS Monitor", why: "embutido" },
    BuiltinNeverTouch { label: "postgres.exe · mysqld.exe · mariadbd.exe · redis-server.exe", why: "embutido · bancos" },
    BuiltinNeverTouch { label: "claude.exe · codex.exe", why: "embutido · CLIs de agente" },
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PressureSettingsView {
    pub config: PressureConfig,
    pub defaults: PressureConfig,
    pub builtins: &'static [BuiltinNeverTouch],
    /// Valores que voltaram ao padrão ou arquivo ilegível.
    pub warning: Option<String>,
    pub path: String,
    /// A ordem da IA conselheira com o provedor das Configurações: "Claude Code, depois Codex, depois só regras".
    pub ai_chain: String,
}

/// A ordem em que a IA conselheira tenta os provedores, terminando em "só regras".
pub fn ai_chain(provider: AiProvider, fallback: bool) -> String {
    let mut names: Vec<&str> = ai::provider_order(provider, fallback).into_iter().map(ai::provider_name).collect();
    names.push("só regras");
    names.join(", depois ")
}

pub fn view(app: &AppHandle) -> PressureSettingsView {
    let state = app.state::<PressureState>();
    let data_dir = app.state::<AppState>().data_dir().to_path_buf();
    PressureSettingsView {
        config: state.config(),
        defaults: PressureConfig::default(),
        builtins: BUILTIN_NEVER_TOUCH,
        warning: state.config_warning(),
        path: config::config_path(&data_dir).display().to_string(),
        ai_chain: {
            let settings = app.state::<AppState>().settings();
            ai_chain(settings.ai_provider, settings.ai_fallback)
        },
    }
}

/// Grava, aplica e acorda o laço para a próxima leitura já usar o novo.
fn store(app: &AppHandle, next: PressureConfig) -> Result<PressureSettingsView, String> {
    let data_dir = app.state::<AppState>().data_dir().to_path_buf();
    config::save(&data_dir, &next).map_err(|err| format!("Não deu para gravar {}: {err}.", config::CONFIG_FILE))?;
    app.state::<PressureState>().set_config(next);
    service::refresh(app);
    Ok(view(app))
}

/// "Salvar" (AC-PG-50): valida de novo e grava os limiares, a CPU e a pausa.
pub fn save(app: &AppHandle, draft: &PressureDraft) -> Result<PressureSettingsView, SaveError> {
    let fields = config::validate_draft(draft);
    if !fields.is_empty() {
        return Err(SaveError { message: "Corrija os campos marcados.".to_string(), fields });
    }
    let mut next = app.state::<PressureState>().config();
    draft.apply_to(&mut next);
    store(app, next).map_err(|message| SaveError { message, fields: Vec::new() })
}

/// Freio preventivo: vale na hora e mantém o estado depois de reabrir o app (AC-PG-51).
pub fn set_preventive_brake(app: &AppHandle, on: bool) -> Result<PressureSettingsView, String> {
    let mut next = app.state::<PressureState>().config();
    next.preventive_brake = on;
    store(app, next)
}

/// IA conselheira: vale na hora (a chamada em curso é cancelada ao desligar) e mantém o estado
/// depois de reabrir o app (AC-PG-51).
pub fn set_ai_advisor(app: &AppHandle, on: bool) -> Result<PressureSettingsView, String> {
    let mut next = app.state::<PressureState>().config();
    next.ai_advisor = on;
    store(app, next)
}

/// Limpeza automática do regenerável: vale na hora (um lote automático em curso pula os itens
/// que faltam) e mantém o estado depois de reabrir o app (AC-PG-51, AC-PG-47).
pub fn set_auto_clean(app: &AppHandle, on: bool) -> Result<PressureSettingsView, String> {
    let mut next = app.state::<PressureState>().config();
    next.auto_clean = on;
    store(app, next)
}

/// "Adicionar" em Configurações: um `.exe` ou uma pasta (AC-PG-52).
pub fn add_never_touch(app: &AppHandle, input: &str) -> Result<PressureSettingsView, String> {
    let item = config::parse_never_touch(input)?;
    let mut next = app.state::<PressureState>().config();
    config::add_never_touch(&mut next, item)?;
    store(app, next)
}

/// "Nunca tocar" numa árvore da Saúde: guarda "{executável} em {pasta}" da raiz.
pub fn add_never_touch_tree(app: &AppHandle, tree_id: &str) -> Result<PressureSettingsView, String> {
    let tree = app.state::<PressureState>().tree(tree_id).ok_or_else(|| "Essa árvore não existe mais.".to_string())?;
    let root = tree.members.iter().find(|m| m.key.pid == tree.root_pid).ok_or_else(|| "Essa árvore não existe mais.".to_string())?;
    let folder = (!tree.cwd.is_empty()).then(|| tree.cwd.clone());
    let item = NeverTouchItem { exe: Some(root.name.clone()), folder };
    let mut next = app.state::<PressureState>().config();
    config::add_never_touch(&mut next, item)?;
    store(app, next)
}

/// "Remover" ou "Tirar de nunca tocar", depois do modal (RULE-15).
pub fn remove_never_touch(app: &AppHandle, label: &str) -> Result<PressureSettingsView, String> {
    let mut next = app.state::<PressureState>().config();
    if !config::remove_never_touch(&mut next, label) {
        return Err("Esse item já saiu da lista.".to_string());
    }
    store(app, next)
}
