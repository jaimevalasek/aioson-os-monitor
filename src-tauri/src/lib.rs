//! Aioson OS Monitor: app de bandeja que vigia o espaço livre do C:.
pub mod ai;
pub mod app_state;
pub mod batch;
pub mod docker;
pub mod elevated;
pub mod history;
pub mod i18n;
pub mod monitor;
pub mod pressure;
pub mod quarantine;
pub mod scan;
pub mod settings;

use tauri::{AppHandle, Manager, RunEvent, State, WebviewWindowBuilder, WindowEvent};

use ai::service::{self as ai_service, AiState};
use ai::selection::{Models, Preview, Selection};
use ai::catalog::{CatalogError, CatalogState, Model};
use app_state::AppState;
use batch::service as batch_service;
use batch::{BatchView, ProposalView};
use docker::engine::PruneOption;
use docker::service::{self as docker_service, DockerState, DockerStatusView};
use monitor::tray;
use monitor::{DiskStatus, MonitorState};
use pressure::autoclean_service::AutoCleanState;
use pressure::away::{AwayDuration, AwayView};
use pressure::away_report::AwayReport;
use pressure::away_service::{self, AwayState};
use pressure::config::PressureDraft;
use pressure::hook_install::{self, AgentCli, HookStatus};
use pressure::relief::KillReport;
use pressure::service::{self as pressure_service, CommandOutcome, LadderCommand, PressureSnapshot, PressureState};
use pressure::settings_service::{self as pressure_settings, PressureSettingsView};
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

/// "Idioma" em Configurações (AC-app-i18n-04): grava e troca todas as janelas e a bandeja na hora.
#[tauri::command]
fn set_language(app: AppHandle, language: String) -> Result<SettingsView, String> {
    settings_service::set_language(&app, &language)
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

/// Tour de primeira abertura (AC-47): aparece até ser concluído ou pulado uma vez.
#[tauri::command]
fn get_tour_done(state: State<'_, AppState>) -> bool {
    settings::store::tour_done(state.data_dir())
}

#[tauri::command]
fn mark_tour_done(state: State<'_, AppState>) -> Result<(), String> {
    settings::store::mark_tour_done(state.data_dir()).map_err(|err| i18n::t_with("app.error.tour_save", &[("err", &err)]))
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
fn get_ai_calls(
    state: State<'_, CatalogState>,
    provider: settings::AiProvider,
    fallback: bool,
    models: Models,
) -> Vec<Preview> {
    Selection::new(provider, fallback, std::time::Duration::ZERO, &models, &state).preview()
}

#[tauri::command]
async fn list_ai_models(
    state: State<'_, CatalogState>,
    provider: settings::AiProvider,
    request_id: String,
) -> Result<Vec<Model>, CatalogError> {
    ai::catalog::list_ai_models(&state, provider, request_id).await
}

#[tauri::command]
fn cancel_ai_catalog(state: State<'_, CatalogState>, provider: settings::AiProvider, request_id: String) {
    state.cancel(provider, &request_id);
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

/// "Abrir Gerenciador de Tarefas" in "fora do Play": every process, in Windows' own tool.
#[tauri::command(async)]
fn open_task_manager() -> Result<(), String> {
    elevated::open_task_manager()
}

/// Saúde (AC-PG-32): a última leitura de pressão e os últimos 10 min do gravador de voo.
#[tauri::command]
fn get_pressure_snapshot(state: State<'_, PressureState>, away: State<'_, AwayState>) -> PressureSnapshot {
    PressureSnapshot { last_stop: away.last_stop(), ..state.snapshot() }
}

/// "Ligar modo ausente" no modal (AC-PG-35): grava o modo e o fim antes de valer.
#[tauri::command]
fn set_away_mode(app: AppHandle, duration: AwayDuration) -> Result<Option<AwayView>, String> {
    away_service::turn_on(&app, duration)
}

/// "Desligar" o modo ausente na faixa, na Saúde, na bandeja ou na volta (AC-PG-37).
#[tauri::command]
fn turn_off_away(app: AppHandle) -> Result<Option<AwayView>, String> {
    away_service::turn_off(&app)
}

/// "Manter ligado" e "Ver relatório" no resumo da volta (AC-PG-38).
#[tauri::command]
fn keep_away(app: AppHandle) -> Option<AwayView> {
    away_service::keep(&app)
}

/// O relatório da última ausência (AC-PG-39).
#[tauri::command(async)]
fn get_away_report(app: AppHandle) -> AwayReport {
    away_service::report(&app)
}

/// "Tentar de novo" nos erros de leitura da Saúde (AC-PG-33): a próxima leitura sai agora.
#[tauri::command]
fn refresh_pressure(app: AppHandle) {
    pressure_service::refresh(&app);
}

/// "Frear" e "Frear de novo" numa árvore (AC-PG-12): prioridade abaixo do normal e Efficiency mode.
#[tauri::command(async)]
fn brake_tree(app: AppHandle, tree_id: String) -> Result<(), String> {
    pressure_service::command(&app, LadderCommand::Brake(tree_id)).map(drop)
}

/// "Desfazer" e "Soltar freio" (AC-PG-12): devolve ao freio preventivo ou à prioridade normal.
#[tauri::command(async)]
fn release_tree(app: AppHandle, tree_id: String) -> Result<(), String> {
    pressure_service::command(&app, LadderCommand::Release(tree_id)).map(drop)
}

/// "Pausar", confirmado no modal (RULE-15): congela a árvore até o teto.
#[tauri::command(async)]
fn pause_tree(app: AppHandle, tree_id: String) -> Result<(), String> {
    pressure_service::command(&app, LadderCommand::Pause(tree_id)).map(drop)
}

/// "Retomar agora" e "Retomar".
#[tauri::command(async)]
fn resume_tree(app: AppHandle, tree_id: String) -> Result<(), String> {
    pressure_service::command(&app, LadderCommand::Resume(tree_id)).map(drop)
}

/// "Encerrar" e "Encerrar os N", confirmados no modal (RULE-15). Devolve o que saiu e a memória.
#[tauri::command(async)]
fn kill_trees(app: AppHandle, tree_ids: Vec<String>, from_ladder: bool) -> Result<KillReport, String> {
    match pressure_service::command(&app, LadderCommand::Kill { tree_ids, from_ladder })? {
        CommandOutcome::Killed(report) => Ok(report),
        CommandOutcome::Done => Ok(KillReport::default()),
    }
}

/// "Cancelar" na contagem da emergência (AC-PG-22): desarma e arma de novo em 2 min.
#[tauri::command(async)]
fn cancel_emergency(app: AppHandle) -> Result<(), String> {
    pressure_service::command(&app, LadderCommand::CancelEmergency).map(drop)
}

/// "Encerrar agora" na contagem (AC-PG-21): confere numa leitura nova e encerra.
#[tauri::command(async)]
fn kill_emergency_now(app: AppHandle) -> Result<(), String> {
    pressure_service::command(&app, LadderCommand::KillEmergencyNow).map(drop)
}

/// "Desfazer" do teto de CPU (AC-PG-25).
#[tauri::command(async)]
fn uncap_tree(app: AppHandle, tree_id: String) -> Result<(), String> {
    pressure_service::command(&app, LadderCommand::Uncap(tree_id)).map(drop)
}

/// "Aviso às sessões dos agentes" (AC-PG-26): o estado do hook em cada CLI.
#[tauri::command(async)]
fn get_session_notice_status() -> Vec<HookStatus> {
    AgentCli::ALL.into_iter().map(hook_install::status).collect()
}

/// "Instalar", confirmado no modal: mescla a entrada do Aioson OS Monitor no arquivo da CLI.
#[tauri::command(async)]
fn install_session_notice(app: AppHandle, cli: AgentCli) -> Result<Vec<HookStatus>, String> {
    let exe = std::env::current_exe().map_err(|err| i18n::t_with("app.error.exe_not_found", &[("err", &err)]))?;
    let data_dir = app.state::<AppState>().data_dir().to_path_buf();
    hook_install::install(cli, &exe, &data_dir)?;
    pressure_service::refresh(&app);
    Ok(get_session_notice_status())
}

/// "Remover", confirmado no modal: tira só a entrada do Aioson OS Monitor.
#[tauri::command(async)]
fn remove_session_notice(app: AppHandle, cli: AgentCli) -> Result<Vec<HookStatus>, String> {
    hook_install::remove(cli)?;
    pressure_service::refresh(&app);
    Ok(get_session_notice_status())
}

/// Configurações de pressão (AC-PG-50 a AC-PG-52).
#[tauri::command]
fn get_pressure_settings(app: AppHandle) -> PressureSettingsView {
    pressure_settings::view(&app)
}

/// "Salvar" das Configurações de pressão: valida de novo e vale na próxima leitura.
#[tauri::command]
fn save_pressure_settings(app: AppHandle, draft: PressureDraft) -> Result<PressureSettingsView, SaveError> {
    pressure_settings::save(&app, &draft)
}

/// Independent early relief policy.
#[tauri::command]
fn set_extra_relief(app: AppHandle, on: bool) -> Result<PressureSettingsView, String> {
    pressure_settings::set_extra_relief(&app, on)
}

#[tauri::command]
fn set_preventive_brake(app: AppHandle, on: bool) -> Result<PressureSettingsView, String> {
    pressure_settings::set_preventive_brake(&app, on)
}

/// Interruptor da IA conselheira: vale na hora; desligada, a escada segue só com regras (AC-PG-43, AC-PG-51).
#[tauri::command]
fn set_ai_advisor(app: AppHandle, on: bool) -> Result<PressureSettingsView, String> {
    pressure_settings::set_ai_advisor(&app, on)
}

/// Interruptor da limpeza automática do regenerável: vale na hora (AC-PG-47, AC-PG-51).
#[tauri::command]
fn set_auto_clean(app: AppHandle, on: bool) -> Result<PressureSettingsView, String> {
    pressure_settings::set_auto_clean(&app, on)
}

/// "Adicionar" no "nunca tocar": um executável ou uma pasta.
#[tauri::command]
fn add_never_touch(app: AppHandle, value: String) -> Result<PressureSettingsView, String> {
    pressure_settings::add_never_touch(&app, &value)
}

/// "Nunca tocar" numa árvore da Saúde: guarda "{executável} em {pasta}".
#[tauri::command]
fn add_never_touch_tree(app: AppHandle, tree_id: String) -> Result<PressureSettingsView, String> {
    pressure_settings::add_never_touch_tree(&app, &tree_id)
}

/// "Remover" ou "Tirar de nunca tocar", confirmado no modal (RULE-15).
#[tauri::command]
fn remove_never_touch(app: AppHandle, label: String) -> Result<PressureSettingsView, String> {
    pressure_settings::remove_never_touch(&app, &label)
}

/// Estado do app, recuperação do que ficou pela metade, primeira leitura, bandeja e janelas.
fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = settings::store::resolve_data_dir(app.path().app_data_dir()?);
    // O idioma (escolha gravada ou o do Windows) vale antes de qualquer texto: a bandeja, as
    // notificações e o aviso do arquivo de configurações já saem nele (RULE-app-i18n-01).
    i18n::apply(settings::store::load(&data_dir).settings.language.as_deref());
    let loaded = settings::store::load(&data_dir);
    app.manage(PressureState::new(&data_dir));
    app.manage(AwayState::new(&data_dir));
    // O cruzamento da primeira leitura (abaixo do aviso ao abrir) já marca a limpeza automática.
    app.manage(AutoCleanState::default());
    app.manage(AppState::new(data_dir, loaded));
    app.manage(MonitorState::default());
    app.manage(AiState::default());
    app.manage(CatalogState::default());
    app.manage(ai::chat::Session::default());
    app.manage(DockerState::default());
    // Os botões da notificação de crítico existem antes da primeira leitura (AC-02).
    monitor::notify::init(app.handle())?;
    // "Desfazer" e "Ver detalhes" das notificações de pressão (AC-PG-29).
    pressure::alerts::init(app.handle())?;
    // Um lote que o app deixou pela metade aparece como interrompido já na primeira tela (AC-32).
    batch_service::recover_on_start(app.handle());
    // Uma compactação do disco do Docker que o app deixou pela metade (AC-41).
    docker_service::recover_on_start(app.handle());
    // Itens vencidos com o app fechado saem do D: agora (AC-36).
    quarantine_service::start(app.handle());
    // Antes das janelas: devolve as prioridades que uma parada do app deixou freadas (AC-PG-17),
    // abre o gravador, guarda "Antes da última parada" (AC-PG-49) e o modo ausente ligado (AC-PG-37);
    // o primeiro `get_pressure_snapshot` da interface já encontra tudo isso.
    pressure_service::start(app.handle());
    let _ = monitor::read_now(app.handle());
    tray::create(app)?;
    // As janelas do tauri.conf.json têm `create: false` e nascem aqui, depois do `manage`:
    // assim o primeiro `invoke` da interface já encontra o estado do app.
    // Aberto pelo início com o Windows (`--minimized`), a janela principal nasce escondida
    // e o app fica só na bandeja (AC-49).
    let starts_in_tray = settings::autostart::launched_minimized(std::env::args_os());
    for config in app.config().app.windows.clone() {
        let builder = WebviewWindowBuilder::from_config(app.handle(), &config)?;
        let builder = if starts_in_tray && config.label == tray::MAIN_WINDOW { builder.visible(false) } else { builder };
        builder.build()?;
    }
    tray::apply_window_titles(app.handle());
    // A entrada do início com o Windows segue o interruptor salvo; o padrão é ligado (AC-44, AC-49).
    let start_with_windows = app.state::<AppState>().settings().start_with_windows;
    if let Err(err) = settings::autostart::sync(app.handle(), start_with_windows) {
        eprintln!("{err}");
    }
    monitor::spawn_loop(app.handle().clone());
    // Memória, CPU e árvores do Play a cada 2 s, com a janela aberta ou fechada (AC-PG-01).
    pressure_service::spawn_loop(app.handle().clone());
    Ok(())
}

fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    match (window.label(), event) {
        // Fechar a janela principal deixa o app na bandeja.
        (tray::MAIN_WINDOW, WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close();
            let _ = window.hide();
        }
        (tray::POPOVER_WINDOW, WindowEvent::Focused(false)) => {
            tray::hide_popover(window.app_handle());
        }
        _ => {}
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Uma só instância: abrir o app de novo traz a janela existente.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // Um segundo início pelo Windows não abre a janela da instância que já roda.
            if !settings::autostart::launched_minimized(&argv) {
                tray::show_main(app, None);
            }
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .args([settings::autostart::MINIMIZED_ARG])
                .build(),
        )
        .plugin(tauri_plugin_positioner::init())
        .plugin(tauri_plugin_notification::init())
        .setup(setup)
        .on_window_event(on_window_event)
        .invoke_handler(tauri::generate_handler![
            get_disk_status,
            get_settings,
            save_settings,
            check_quarantine_dir,
            set_theme,
            set_language,
            add_scan_root,
            remove_scan_root,
            add_protected_path,
            remove_protected_path,
            open_main_window,
            get_tour_done,
            mark_tour_done,
            start_scan,
            get_scan_snapshot,
            retry_ai_review,
            get_ai_calls,
            list_ai_models,
            cancel_ai_catalog,
            ai::chat::ask_monitor,
            ai::chat::check_comparison,
            ai::chat::cancel_monitor,
            ai::chat::clear_monitor,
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
            open_docker_desktop,
            open_task_manager,
            get_pressure_snapshot,
            refresh_pressure,
            brake_tree,
            release_tree,
            pause_tree,
            resume_tree,
            kill_trees,
            get_pressure_settings,
            save_pressure_settings,
            set_extra_relief,
            set_preventive_brake,
            set_ai_advisor,
            set_auto_clean,
            add_never_touch,
            add_never_touch_tree,
            remove_never_touch,
            cancel_emergency,
            kill_emergency_now,
            uncap_tree,
            get_session_notice_status,
            install_session_notice,
            remove_session_notice,
            set_away_mode,
            turn_off_away,
            keep_away,
            get_away_report
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Saída normal: retoma pausas, tira tetos de CPU e devolve as prioridades freadas (RULE-07)
            // e grava a marca no gravador de voo, que separa um reinício de uma parada inesperada.
            if let RunEvent::Exit = event {
                app.state::<ai::chat::Session>().reset();
                pressure_service::on_exit(app);
            }
        });
}
