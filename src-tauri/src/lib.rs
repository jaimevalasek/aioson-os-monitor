//! Aioson OS Monitor: app de bandeja que vigia o espaço livre do C:.
pub mod ai;
pub mod app_state;
pub mod batch;
pub mod docker;
pub mod elevated;
pub mod history;
pub mod monitor;
pub mod quarantine;
pub mod scan;
pub mod settings;

use tauri::{AppHandle, Manager, State, WebviewWindowBuilder, WindowEvent};

use ai::service::{self as ai_service, AiCalls, AiState};
use app_state::AppState;
use batch::service as batch_service;
use batch::{BatchView, ProposalView};
use docker::engine::PruneOption;
use docker::service::{self as docker_service, DockerState, DockerStatusView};
use monitor::tray;
use monitor::{DiskStatus, MonitorState};
use quarantine::QuarantineView;
use quarantine::service::{self as quarantine_service, RestoreResultView};
use scan::service::{self as scan_service, ScanSnapshot};
use settings::Theme;
use settings::service::{self as settings_service, SaveError, SettingsView};
use settings::validate::SettingsDraft;

#[tauri::command]
fn get_disk_status(state: State<'_, AppState>) -> Result<DiskStatus, String> {
    state.reading()
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> SettingsView {
    settings_service::view(&state)
}

/// "Salvar configurações" (AC-44, AC-45): grava e aplica sem reiniciar.
#[tauri::command]
fn save_settings(app: AppHandle, draft: SettingsDraft) -> Result<SettingsView, SaveError> {
    settings_service::save(&app, &draft)
}

/// Ao sair do campo da quarentena: o drive existe e o espaço livre nele.
#[tauri::command(async)]
fn check_quarantine_dir(state: State<'_, AppState>, path: String) -> Result<u64, String> {
    settings_service::check_quarantine_dir(&state, &path)
}

#[tauri::command]
fn set_theme(app: AppHandle, theme: Theme) -> Result<SettingsView, String> {
    settings_service::set_theme(&app, theme)
}

/// Raízes da varredura e caminhos protegidos só se adicionam e removem (AC-46).
#[tauri::command]
fn add_scan_root(app: AppHandle, path: String) -> Result<SettingsView, String> {
    settings_service::add_scan_root(&app, &path)
}

#[tauri::command]
fn remove_scan_root(app: AppHandle, path: String) -> Result<SettingsView, String> {
    settings_service::remove_scan_root(&app, &path)
}

#[tauri::command]
fn add_protected_path(app: AppHandle, path: String) -> Result<SettingsView, String> {
    settings_service::add_protected_path(&app, &path)
}

/// "Remover proteção" confirmado no modal.
#[tauri::command]
fn remove_protected_path(app: AppHandle, path: String) -> Result<SettingsView, String> {
    settings_service::remove_protected_path(&app, &path)
}

#[tauri::command]
fn open_main_window(app: AppHandle, route: Option<String>) {
    tray::show_main(&app, route.as_deref());
}

/// "Analisar agora" (AC-08): devolve o estado "varrendo"; o resultado chega pelo evento `scan-finished`.
#[tauri::command]
fn start_scan(app: AppHandle) -> Result<ScanSnapshot, String> {
    scan_service::start(&app)
}

#[tauri::command]
fn get_scan_snapshot(state: State<'_, AppState>) -> ScanSnapshot {
    state.scan_snapshot()
}

/// "Tentar de novo" no aviso "Revisão por IA indisponível" (AC-17); a resposta chega por `ai-review-updated`.
#[tauri::command]
fn retry_ai_review(app: AppHandle, report_started_at_ms: i64) -> Result<(), String> {
    ai_service::retry(&app, report_started_at_ms)
}

/// "Chamada que o app faz" em Configurações: o argv real de cada provedor.
#[tauri::command]
fn get_ai_calls() -> AiCalls {
    ai_service::calls()
}

/// "Ignorar sempre" (AC-22).
#[tauri::command]
fn protect_candidate(app: AppHandle, id: String) -> Result<ScanSnapshot, String> {
    scan_service::protect_candidate(&app, &id)
}

/// "Desfazer" do "Ignorar sempre".
#[tauri::command]
fn unprotect_candidate(app: AppHandle, id: String) -> Result<ScanSnapshot, String> {
    scan_service::unprotect_candidate(&app, &id)
}

/// "Revisar e confirmar" (AC-23): o lote dos itens marcados, para o modal.
#[tauri::command]
fn prepare_batch(app: AppHandle, report_started_at_ms: i64, ids: Vec<String>) -> Result<ProposalView, String> {
    batch_service::prepare(&app, report_started_at_ms, &ids)
}

/// "Cancelar" ou Esc no modal do lote.
#[tauri::command]
fn discard_batch_proposal(app: AppHandle, proposal_id: String) {
    batch_service::discard(&app, &proposal_id);
}

/// "Limpar X GB" no modal: executa só o lote mostrado (AC-24); o progresso chega por `batch-progress`.
#[tauri::command]
fn confirm_batch(app: AppHandle, proposal_id: String) -> Result<BatchView, String> {
    batch_service::confirm(&app, &proposal_id)
}

/// "Cancelar" na execução (AC-31).
#[tauri::command]
fn cancel_batch(app: AppHandle) -> Result<BatchView, String> {
    batch_service::cancel(&app)
}

#[tauri::command]
fn get_batch_view(state: State<'_, AppState>) -> Option<BatchView> {
    state.batch_view()
}

/// Lotes do Histórico, do mais recente ao mais antigo (AC-33).
#[tauri::command]
fn get_history(state: State<'_, AppState>) -> Vec<BatchView> {
    history::read_batches(state.data_dir())
}

/// Saídas da quarentena no Histórico (restaurar, apagar agora, expirar), da mais recente à mais antiga.
#[tauri::command]
fn get_quarantine_log(state: State<'_, AppState>) -> Vec<history::QuarantineEvent> {
    history::read_quarantine_events(state.data_dir())
}

/// Tela Quarentena e widget do Painel (AC-34, AC-37).
#[tauri::command]
fn get_quarantine(app: AppHandle) -> QuarantineView {
    quarantine_service::view(&app)
}

/// "Restaurar" confirmado no modal (AC-35); roda fora da thread da janela.
#[tauri::command(async)]
fn restore_quarantine_item(app: AppHandle, id: String) -> Result<RestoreResultView, String> {
    quarantine_service::restore(&app, &id)
}

/// "Apagar agora" confirmado no modal (AC-36).
#[tauri::command(async)]
fn purge_quarantine_item(app: AppHandle, id: String) -> Result<QuarantineView, String> {
    quarantine_service::purge(&app, &id)
}

/// Tela Docker (`fresh`) e widget do Painel (aceita a leitura do último minuto) (AC-38).
#[tauri::command(async)]
fn get_docker_status(app: AppHandle, fresh: bool) -> DockerStatusView {
    docker_service::status(&app, fresh)
}

/// Etapa 1 confirmada no modal do prune (AC-39).
#[tauri::command(async)]
fn prune_docker(app: AppHandle, options: Vec<PruneOption>) -> Result<DockerStatusView, String> {
    docker_service::prune(&app, &options)
}

/// Etapa 2 confirmada no modal "Parar o Docker e o WSL agora?" (AC-40).
#[tauri::command(async)]
fn stop_docker(app: AppHandle) -> Result<DockerStatusView, String> {
    docker_service::stop(&app)
}

/// Etapa 3 confirmada no modal da compactação (AC-41); pede o UAC.
#[tauri::command(async)]
fn compact_docker_disk(app: AppHandle, is_plugged_in_confirmed: bool) -> Result<DockerStatusView, String> {
    docker_service::compact(&app, is_plugged_in_confirmed)
}

/// Etapa 4 (AC-42), ou iniciar o Docker parado para o prune.
#[tauri::command(async)]
fn start_docker(app: AppHandle) -> Result<DockerStatusView, String> {
    docker_service::start(&app)
}

/// "Abrir o Docker Desktop" no guia de mudança para o D: (AC-43).
#[tauri::command]
fn open_docker_desktop(app: AppHandle) -> Result<(), String> {
    docker_service::open_desktop(&app)
}

/// Estado do app, recuperação do que ficou pela metade, primeira leitura, bandeja e janelas.
fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = settings::store::resolve_data_dir(app.path().app_data_dir()?);
    let loaded = settings::store::load(&data_dir);
    app.manage(AppState::new(data_dir, loaded));
    app.manage(MonitorState::default());
    app.manage(AiState::default());
    app.manage(DockerState::default());
    // Os botões da notificação de crítico existem antes da primeira leitura (AC-02).
    monitor::notify::init(app.handle())?;
    // Um lote que o app deixou pela metade aparece como interrompido já na primeira tela (AC-32).
    batch_service::recover_on_start(app.handle());
    // Uma compactação do disco do Docker que o app deixou pela metade (AC-41).
    docker_service::recover_on_start(app.handle());
    // Itens vencidos com o app fechado saem do D: agora (AC-36).
    quarantine_service::start(app.handle());
    let _ = monitor::read_now(app.handle());
    tray::create(app)?;
    // As janelas do tauri.conf.json têm `create: false` e nascem aqui, depois do `manage`:
    // assim o primeiro `invoke` da interface já encontra o estado do app.
    for config in app.config().app.windows.clone() {
        WebviewWindowBuilder::from_config(app.handle(), &config)?.build()?;
    }
    monitor::spawn_loop(app.handle().clone());
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Uma só instância: abrir o app de novo traz a janela existente.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            tray::show_main(app, None);
        }))
        .plugin(tauri_plugin_positioner::init())
        .plugin(tauri_plugin_notification::init())
        .setup(setup)
        .on_window_event(|window, event| match (window.label(), event) {
            // Fechar a janela principal deixa o app na bandeja.
            (tray::MAIN_WINDOW, WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                let _ = window.hide();
            }
            (tray::POPOVER_WINDOW, WindowEvent::Focused(false)) => {
                tray::hide_popover(window.app_handle());
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_disk_status,
            get_settings,
            save_settings,
            check_quarantine_dir,
            set_theme,
            add_scan_root,
            remove_scan_root,
            add_protected_path,
            remove_protected_path,
            open_main_window,
            start_scan,
            get_scan_snapshot,
            retry_ai_review,
            get_ai_calls,
            protect_candidate,
            unprotect_candidate,
            prepare_batch,
            discard_batch_proposal,
            confirm_batch,
            cancel_batch,
            get_batch_view,
            get_history,
            get_quarantine_log,
            get_quarantine,
            restore_quarantine_item,
            purge_quarantine_item,
            get_docker_status,
            prune_docker,
            stop_docker,
            compact_docker_disk,
            start_docker,
            open_docker_desktop
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
