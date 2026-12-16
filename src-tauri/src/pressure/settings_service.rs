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
use crate::i18n::{t, t_with};
use crate::settings::service::SaveError;

/// Um item embutido do "nunca tocar": sem "Remover".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinNeverTouch {
    pub label: String,
    pub why: String,
}

/// O que é protegido por padrão (as árvores do Play, dos bancos e das CLIs já vêm com o motivo),
/// no idioma em uso.
pub fn builtin_never_touch() -> Vec<BuiltinNeverTouch> {
    let item = |label: String, why: &str| BuiltinNeverTouch { label, why: t(why) };
    vec![
        item(t("pressure_be.builtin.play_label"), "pressure_be.builtin.why"),
        item("Aioson OS Monitor".to_string(), "pressure_be.builtin.why"),
        item("postgres.exe · mysqld.exe · mariadbd.exe · redis-server.exe".to_string(), "pressure_be.builtin.why_databases"),
        item("claude.exe · codex.exe".to_string(), "pressure_be.builtin.why_agent_clis"),
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PressureSettingsView {
    pub config: PressureConfig,
    pub defaults: PressureConfig,
    pub builtins: Vec<BuiltinNeverTouch>,
    /// Valores que voltaram ao padrão ou arquivo ilegível.
    pub warning: Option<String>,
    pub path: String,
    /// A ordem da IA conselheira com o provedor das Configurações: "Claude Code, depois Codex, depois só regras".
    pub ai_chain: String,
}

/// A ordem em que a IA conselheira tenta os provedores, terminando em "só regras".
pub fn ai_chain(selection: &ai::selection::Selection) -> String {
    let mut names: Vec<&str> = selection.eligible().map(ai::provider_name).collect();
    let rules_only = t("pressure_be.ai_chain.rules_only");
    names.push(&rules_only);
    names.join(&t("pressure_be.ai_chain.then"))
}

pub fn set_extra_relief(app: &AppHandle, on: bool) -> Result<PressureSettingsView, String> {
    let mut next = app.state::<PressureState>().config();
    next.extra_relief = Some(on);
    store(app, next)
}

pub fn view(app: &AppHandle) -> PressureSettingsView {
    let state = app.state::<PressureState>();
    let data_dir = app.state::<AppState>().data_dir().to_path_buf();
    PressureSettingsView {
        config: state.config(),
        defaults: PressureConfig::default(),
        builtins: builtin_never_touch(),
        warning: state.config_warning(),
        path: config::config_path(&data_dir).display().to_string(),
        ai_chain: {
            let settings = app.state::<AppState>().settings();
            ai_chain(&ai::selection::Selection::from_settings(&settings, &app.state::<ai::catalog::CatalogState>()))
        },
    }
}

/// Grava, aplica e acorda o laço para a próxima leitura já usar o novo.
fn store(app: &AppHandle, mut next: PressureConfig) -> Result<PressureSettingsView, String> {
    next.resolve_extra();
    let data_dir = app.state::<AppState>().data_dir().to_path_buf();
    config::save(&data_dir, &next)
        .map_err(|err| t_with("pressure_be.config.save_failed", &[("file", &config::CONFIG_FILE), ("err", &err)]))?;
    app.state::<PressureState>().set_config(next);
    service::refresh(app);
    Ok(view(app))
}

/// "Salvar" (AC-PG-50): valida de novo e grava os limiares, a CPU e a pausa.
pub fn save(app: &AppHandle, draft: &PressureDraft) -> Result<PressureSettingsView, SaveError> {
    let fields = config::validate_draft(draft);
    if !fields.is_empty() {
        return Err(SaveError { message: t("pressure_be.validate.fix_fields"), fields });
    }
    let mut next = app.state::<PressureState>().config();
    draft.apply_to(&mut next);
    store(app, next).map_err(|message| SaveError { message, fields: Vec::new() })
}

/// Freio preventivo: vale na hora e mantém o estado depois de reabrir o app (AC-PG-51).
pub fn set_preventive_brake(app: &AppHandle, on: bool) -> Result<PressureSettingsView, String> {
    let mut next = app.state::<PressureState>().config();
    next.resolve_extra();
    next.preventive_brake = on;
    store(app, next)
}

/// IA conselheira: vale na hora (a chamada em curso é cancelada ao desligar) e mantém o estado
/// depois de reabrir o app (AC-PG-51).
pub fn set_ai_advisor(app: &AppHandle, on: bool) -> Result<PressureSettingsView, String> {
    let mut next = app.state::<PressureState>().config();
    next.ai_advisor = on;
    let saved = store(app, next)?;
    if !on { service::cancel_advisor(app); }
    Ok(saved)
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
    let tree = app.state::<PressureState>().tree(tree_id).ok_or_else(|| t("pressure_be.tree_gone"))?;
    let root = tree.members.iter().find(|m| m.key.pid == tree.root_pid).ok_or_else(|| t("pressure_be.tree_gone"))?;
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
        return Err(t("pressure_be.never_touch.already_removed"));
    }
    store(app, next)
}
