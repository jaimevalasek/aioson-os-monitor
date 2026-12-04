//! Tela Docker: lê o estado real (disco, uso, contexto, distros) e conduz as quatro etapas da
//! AC-39 a AC-42, uma operação do Docker por vez. Nada sai sem o modal confirmado na tela (RULE-01).
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::engine::{self, CommandRunner, ContextInfo, DockerUsage, PruneOption, PruneOptionView, SystemRunner};
use super::registry::{self, DesktopInstall, RegistryDistro};
use super::vhdx::{self, CompactionMethod, DiscoveryInput, SystemFiles, VhdxFiles, VhdxLocation, VhdxSource};
use super::wsl::{self, DistroView};
use crate::app_state::{AppState, lock};
use crate::batch::journal::{self, CompactionRecord};
use crate::elevated::{ElevatedOperation, ElevatedRequest, ElevatedResponse, ElevatedSender, SystemElevation};
use crate::monitor;
use crate::scan::service::now_ms;

pub const UPDATED_EVENT: &str = "docker-updated";
pub const UAC_REFUSED: &str = "Permissão de administrador recusada";
/// Leitura que o Painel reaproveita sem rodar o `docker system df` de novo.
const CACHE_MS: i64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EngineState {
    Running,
    Stopped,
    Starting,
    NotInstalled,
    Unreachable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskView {
    pub path: String,
    pub size_bytes: Option<u64>,
    pub is_on_c: bool,
    pub source: VhdxSource,
}

/// O que a tela Docker mostra, lido agora do sistema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerReading {
    pub engine: EngineState,
    /// Explicação do estado quando o engine não está rodando (BR-13).
    pub engine_note: Option<String>,
    pub desktop_version: Option<String>,
    /// Versão abaixo da 4.98.0: o guia pede para atualizar antes de mover (AC-43).
    pub move_needs_update: bool,
    pub context: Option<ContextInfo>,
    /// Por que o prune está indisponível (engine parado ou contexto que não é o local, BR-18).
    pub prune_blocked: Option<String>,
    pub disk: Option<DiskView>,
    pub usage: Option<DockerUsage>,
    pub prune_options: Vec<PruneOptionView>,
    pub pair_warning: String,
    pub running_containers: Vec<String>,
    pub distros: Vec<DistroView>,
    pub running_distros: Vec<String>,
    /// Por que a compactação ainda não pode rodar (AC-41).
    pub compact_blocked: Option<String>,
    pub read_at_ms: i64,
}

/// O que o sistema já sabe sem a CLI do Docker: registro e local do disco.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HostInfo {
    pub distros: Vec<RegistryDistro>,
    pub install: DesktopInstall,
    pub disk: Option<VhdxLocation>,
}

impl HostInfo {
    pub fn from_system() -> Self {
        let distros = registry::wsl_distros();
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let base = wsl::docker_distro_base(&distros);
        let disk = match (var("APPDATA"), var("LOCALAPPDATA")) {
            (Some(app_data), Some(local_app_data)) => {
                vhdx::discover(&DiscoveryInput { app_data: &app_data, local_app_data: &local_app_data, docker_distro_base: base.as_deref() })
            }
            _ => None,
        };
        Self { distros, install: registry::docker_desktop(), disk }
    }
}

pub fn system_runner(install: &DesktopInstall) -> SystemRunner {
    let path_dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    SystemRunner { docker: engine::find_docker(&path_dirs, install.install_location.as_deref()) }
}

fn engine_note(engine: EngineState, detail: Option<&str>) -> Option<String> {
    match engine {
        EngineState::Running => None,
        EngineState::Stopped => Some("O Docker Desktop está parado. O prune precisa dele rodando; a compactação só roda com ele parado.".to_string()),
        EngineState::Starting => Some("O Docker Desktop está iniciando. Leia de novo em alguns segundos.".to_string()),
        EngineState::NotInstalled => Some("O Docker Desktop não está instalado neste PC: não há disco do Docker para limpar.".to_string()),
        EngineState::Unreachable => Some(format!(
            "O Docker Desktop está aberto, mas o engine não respondeu{}. Leia de novo em instantes; se continuar, pare o Docker no passo 2.",
            detail.map(|d| format!(" ({d})")).unwrap_or_default()
        )),
    }
}

const PRUNE_NEEDS_ENGINE: &str = "O prune usa os comandos do próprio Docker e precisa dele rodando.";

/// Pré-condições da compactação que o app confere (AC-41); "na tomada" é o modal que confirma.
pub fn compact_refusal(engine: EngineState, running_distros: &[String], disk: Option<&Path>, is_free: impl FnOnce(&Path) -> bool) -> Option<String> {
    let Some(disk) = disk else { return Some("O disco do Docker não foi encontrado.".to_string()) };
    if matches!(engine, EngineState::Running | EngineState::Starting) {
        return Some("Pare o Docker no passo 2 antes de compactar.".to_string());
    }
    if !running_distros.is_empty() {
        return Some(format!("Ainda há distros WSL rodando ({}). Pare o WSL no passo 2.", running_distros.join(", ")));
    }
    (!is_free(disk)).then(|| vhdx::IN_USE.to_string())
}

fn engine_state(runner: &dyn CommandRunner, install: &DesktopInstall, version: &engine::EngineVersion, cli_missing: bool) -> EngineState {
    if version.is_reachable() {
        return EngineState::Running;
    }
    if cli_missing && install.version.is_none() && install.install_location.is_none() {
        return EngineState::NotInstalled;
    }
    match runner.run(&engine::desktop_status_spec()).ok().and_then(|out| engine::parse_desktop_status(&out)).as_deref() {
        Some("stopped") => EngineState::Stopped,
        Some("starting") => EngineState::Starting,
        None if cli_missing => EngineState::Stopped,
        _ => EngineState::Unreachable,
    }
}

/// Por que o `docker version` não trouxe o engine, para a nota da tela.
fn version_detail(output: &Result<engine::CommandOutput, String>) -> Option<String> {
    match output {
        Err(err) if err.contains("passou de") => Some("sem resposta em 20 s".to_string()),
        Err(err) => Some(err.clone()),
        Ok(out) => (!out.success()).then(|| out.error_summary()),
    }
}

/// O que só o engine rodando informa: uso, opções do prune e containers em execução.
#[derive(Default)]
struct EngineDetails {
    prune_blocked: Option<String>,
    usage: Option<DockerUsage>,
    prune_options: Vec<PruneOptionView>,
    running_containers: Vec<String>,
}

/// Engine local conferido: `df`, `df -v` e `ps` em paralelo.
fn measure_local(runner: &dyn CommandRunner, ctx: &ContextInfo) -> EngineDetails {
    let (df, verbose, ps) = thread::scope(|scope| {
        let df = scope.spawn(|| runner.run(&engine::df_spec(&ctx.name)));
        let verbose = scope.spawn(|| runner.run(&engine::df_verbose_spec(&ctx.name)));
        let ps = runner.run(&engine::running_containers_spec(&ctx.name));
        (df.join().ok().and_then(Result::ok), verbose.join().ok().and_then(Result::ok), ps)
    });
    let running_containers = ps.map(|o| engine::parse_names(&o.stdout)).unwrap_or_default();
    match df.and_then(|o| engine::parse_df(&o.stdout)).zip(verbose.and_then(|o| engine::parse_df_verbose(&o.stdout))) {
        Some((usage, breakdown)) => EngineDetails {
            prune_options: engine::prune_option_views(&usage, &breakdown, &ctx.name),
            usage: Some(usage),
            running_containers,
            prune_blocked: None,
        },
        None => EngineDetails {
            prune_blocked: Some("Não foi possível ler o uso do Docker (docker system df). Tente ler de novo.".to_string()),
            running_containers,
            ..EngineDetails::default()
        },
    }
}

fn read_engine(runner: &dyn CommandRunner, context: Option<&ContextInfo>, version: &engine::EngineVersion) -> EngineDetails {
    let refusal = context.map_or_else(|| Some(reason_or_default(None)), |ctx| engine::context_refusal(ctx, version));
    match (refusal, context) {
        (None, Some(ctx)) => measure_local(runner, ctx),
        (refusal, _) => EngineDetails {
            prune_blocked: Some(reason_or_default(refusal)),
            // Os containers que param no passo 2 são os do Docker Desktop local.
            running_containers: runner
                .run(&engine::running_containers_spec(engine::DESKTOP_CONTEXT))
                .ok()
                .filter(|o| o.success())
                .map(|o| engine::parse_names(&o.stdout))
                .unwrap_or_default(),
            ..EngineDetails::default()
        },
    }
}

/// Lê tudo o que a tela mostra. Com o engine rodando e o contexto local, mede o uso e as opções.
pub fn read_status(runner: &dyn CommandRunner, host: &HostInfo, files: &dyn VhdxFiles) -> DockerReading {
    let version_output = runner.run(&engine::version_spec(None));
    let version = version_output.as_ref().map(|out| engine::parse_version(&out.stdout)).unwrap_or_default();
    let cli_missing = matches!(&version_output, Err(err) if err == engine::CLI_MISSING);
    let context = if cli_missing { None } else { runner.run(&engine::context_inspect_spec()).ok().and_then(|out| engine::parse_context(&out.stdout)) };
    let state = engine_state(runner, &host.install, &version, cli_missing);
    let details = if state == EngineState::Running {
        read_engine(runner, context.as_ref(), &version)
    } else {
        EngineDetails { prune_blocked: Some(PRUNE_NEEDS_ENGINE.to_string()), ..EngineDetails::default() }
    };
    let running_distros = runner.run(&engine::wsl_running_spec()).map(|o| wsl::running_names(&o.stdout, &host.distros)).unwrap_or_default();
    let desktop_version = host.install.version.clone().or_else(|| version.desktop_version());
    let disk_path = host.disk.as_ref().map(|d| d.path.as_path());
    DockerReading {
        engine: state,
        engine_note: engine_note(state, version_detail(&version_output).as_deref()),
        move_needs_update: desktop_version.as_deref().and_then(|v| engine::version_at_least(v, engine::MOVE_MIN_VERSION)) == Some(false),
        desktop_version,
        context,
        prune_blocked: details.prune_blocked,
        disk: host.disk.as_ref().map(|d| DiskView {
            path: d.path.display().to_string(),
            size_bytes: files.size(&d.path),
            is_on_c: wsl::is_on_c(&d.path),
            source: d.source,
        }),
        usage: details.usage,
        prune_options: details.prune_options,
        pair_warning: engine::PAIR_WARNING.to_string(),
        running_containers: details.running_containers,
        distros: wsl::list(&host.distros, &running_distros, |path| files.size(path)),
        compact_blocked: compact_refusal(state, &running_distros, disk_path, |path| files.is_free(path)),
        running_distros,
        read_at_ms: now_ms(),
    }
}

fn reason_or_default(reason: Option<String>) -> String {
    reason.unwrap_or_else(|| "Não foi possível ler o contexto atual do Docker. O prune fica bloqueado.".to_string())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PruneStepView {
    pub command: String,
    pub error: Option<String>,
}

/// Resultado da etapa 1: espaço liberado dentro do disco virtual; o C: ainda não mudou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PruneResultView {
    pub freed_bytes: Option<u64>,
    pub steps: Vec<PruneStepView>,
    pub disk_bytes: Option<u64>,
    pub finished_at_ms: i64,
}

fn usage_total(runner: &dyn CommandRunner, context: &str) -> Option<u64> {
    runner.run(&engine::df_spec(context)).ok().and_then(|o| engine::parse_df(&o.stdout)).map(|u| u.total_bytes())
}

/// Roda as opções confirmadas no modal, na ordem da AC-39, no contexto conferido agora.
pub fn run_prune(runner: &dyn CommandRunner, options: &[PruneOption], disk: Option<&Path>, files: &dyn VhdxFiles) -> Result<PruneResultView, String> {
    if options.is_empty() {
        return Err("Nenhuma opção marcada.".to_string());
    }
    let version = runner.run(&engine::version_spec(None)).map(|o| engine::parse_version(&o.stdout)).unwrap_or_default();
    if !version.is_reachable() {
        return Err(PRUNE_NEEDS_ENGINE.to_string());
    }
    let context = runner.run(&engine::context_inspect_spec()).ok().and_then(|o| engine::parse_context(&o.stdout));
    let context = match context {
        Some(ctx) => match engine::context_refusal(&ctx, &version) {
            None => ctx,
            Some(reason) => return Err(reason),
        },
        None => return Err(reason_or_default(None)),
    };
    let before = usage_total(runner, &context.name);
    let steps = engine::prune_commands(options, &context.name)
        .iter()
        .map(|spec| PruneStepView {
            command: spec.display(),
            error: match runner.run(spec) {
                Ok(out) if out.success() => None,
                Ok(out) => Some(out.error_summary()),
                Err(err) => Some(err),
            },
        })
        .collect();
    let after = usage_total(runner, &context.name);
    Ok(PruneResultView {
        freed_bytes: before.zip(after).map(|(b, a)| b.saturating_sub(a)),
        steps,
        disk_bytes: disk.and_then(|d| files.size(d)),
        finished_at_ms: now_ms(),
    })
}

/// Espera antes de conferir o WSL: a limpeza do Docker Desktop fechando pode religar uma distro
/// (a integração com o Ubuntu) logo depois do `wsl --shutdown`.
pub const WSL_SETTLE: Duration = Duration::from_secs(5);
const WSL_ROUNDS: usize = 3;

/// Etapa 2 (AC-40): para o Docker Desktop e todas as distros WSL.
pub fn run_stop(runner: &dyn CommandRunner, distros: &[RegistryDistro], settle: Duration) -> Result<(), String> {
    let mut errors = Vec::new();
    match runner.run(&engine::desktop_stop_spec()) {
        Ok(out) if out.success() => {}
        Ok(out) => errors.push(format!("docker desktop stop: {}", out.error_summary())),
        Err(err) => errors.push(err),
    }
    if let Err(err) = shutdown_wsl(runner, distros, settle) {
        errors.push(err);
    }
    if errors.is_empty() { Ok(()) } else { Err(format!("Não foi possível parar tudo ({}).", errors.join("; "))) }
}

/// `wsl --shutdown` até nenhuma distro voltar a rodar depois da espera, em até `WSL_ROUNDS` rodadas.
fn shutdown_wsl(runner: &dyn CommandRunner, distros: &[RegistryDistro], settle: Duration) -> Result<(), String> {
    let mut problem = String::new();
    for _ in 0..WSL_ROUNDS {
        let failure = match runner.run(&engine::wsl_shutdown_spec()) {
            Ok(out) if out.success() => None,
            Ok(out) => Some(format!("wsl --shutdown: {}", out.error_summary())),
            Err(err) => Some(err),
        };
        thread::sleep(settle);
        let still = runner.run(&engine::wsl_running_spec()).map(|o| wsl::running_names(&o.stdout, distros)).unwrap_or_default();
        if still.is_empty() {
            return Ok(());
        }
        let running = format!("ainda rodando: {}", still.join(", "));
        problem = match failure {
            Some(failure) => format!("{failure}; {running}"),
            None => running,
        };
    }
    Err(problem)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CompactionStatus {
    Done,
    Failed,
    Refused,
    /// O app fechou no meio; o resultado foi conferido ao reabrir (BR-19).
    Recovered,
}

/// Resultado da etapa 3, mostrado na tela com o tamanho antes e depois.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactionView {
    pub path: String,
    pub status: CompactionStatus,
    pub before_bytes: Option<u64>,
    pub after_bytes: Option<u64>,
    pub method: Option<CompactionMethod>,
    pub is_detached: bool,
    pub error: Option<String>,
    pub started_at_ms: i64,
    pub finished_at_ms: i64,
}

/// Etapa 3 (AC-41): confere as pré-condições, grava o passo no diário, pede o UAC e devolve o
/// resultado medido pelo processo elevado.
pub fn run_compaction(
    reading: &DockerReading,
    is_plugged_in_confirmed: bool,
    data_dir: &Path,
    elevator: &dyn ElevatedSender,
    files: &dyn VhdxFiles,
) -> Result<CompactionView, String> {
    if !is_plugged_in_confirmed {
        return Err("Confirme que o PC está na tomada antes de compactar.".to_string());
    }
    if let Some(reason) = &reading.compact_blocked {
        return Err(reason.clone());
    }
    let path = PathBuf::from(&reading.disk.as_ref().ok_or("O disco do Docker não foi encontrado.")?.path);
    let started_at_ms = now_ms();
    let before_bytes = files.size(&path);
    let record = CompactionRecord { path: path.clone(), started_at_ms, before_bytes };
    journal::write_compaction(data_dir, &record).map_err(|err| format!("Não foi possível gravar o passo da compactação ({err})."))?;
    let response = elevator.send(&ElevatedRequest::compact_vhdx(path.clone()));
    journal::clear_compaction(data_dir);
    let base = CompactionView {
        path: path.display().to_string(),
        status: CompactionStatus::Failed,
        before_bytes,
        after_bytes: files.size(&path),
        method: None,
        is_detached: files.is_free(&path),
        error: None,
        started_at_ms,
        finished_at_ms: now_ms(),
    };
    Ok(match response {
        ElevatedResponse::Refused => CompactionView { status: CompactionStatus::Refused, error: Some(UAC_REFUSED.to_string()), ..base },
        ElevatedResponse::Failed(reason) => CompactionView { error: Some(reason), ..base },
        ElevatedResponse::Finished(result) => match result.compaction {
            Some(report) => CompactionView {
                status: if report.error.is_none() { CompactionStatus::Done } else { CompactionStatus::Failed },
                before_bytes: report.before_bytes.or(base.before_bytes),
                after_bytes: report.after_bytes.or(base.after_bytes),
                method: report.method,
                is_detached: report.is_detached,
                error: report.error,
                ..base
            },
            None => CompactionView { error: Some(result.error.unwrap_or_else(|| "A compactação não informou o resultado.".to_string())), ..base },
        },
    })
}

/// Ao reabrir com uma compactação no diário (BR-19): o resultado que o processo elevado deixou e o
/// estado do arquivo agora, conferindo que o disco foi desanexado.
pub fn recover_compaction(data_dir: &Path, files: &dyn VhdxFiles) -> Option<CompactionView> {
    let record = journal::read_compaction(data_dir)?;
    let left = crate::elevated::read_left_result(data_dir, ElevatedOperation::CompactVhdx).and_then(|r| r.compaction);
    let is_detached = files.is_free(&record.path);
    let view = CompactionView {
        path: record.path.display().to_string(),
        status: CompactionStatus::Recovered,
        before_bytes: record.before_bytes.or(left.as_ref().and_then(|r| r.before_bytes)),
        after_bytes: files.size(&record.path),
        method: left.as_ref().and_then(|r| r.method),
        is_detached,
        error: match (&left, is_detached) {
            (Some(report), _) if report.error.is_some() => report.error.clone(),
            (None, true) => Some("O app fechou antes de receber o resultado da compactação. O disco está desanexado.".to_string()),
            (_, false) => Some("O disco virtual continua em uso. Se o Docker não está aberto, reinicie o Windows antes de abrir o Docker.".to_string()),
            _ => None,
        },
        started_at_ms: record.started_at_ms,
        finished_at_ms: now_ms(),
    };
    journal::clear_compaction(data_dir);
    crate::elevated::clear_left_files(data_dir, ElevatedOperation::CompactVhdx);
    Some(view)
}

/// Etapa 4 (AC-42): reinicia o Docker Desktop.
pub fn run_start(runner: &dyn CommandRunner) -> Result<(), String> {
    match runner.run(&engine::desktop_start_spec()) {
        Ok(out) if out.success() => Ok(()),
        Ok(out) => Err(format!("O Docker Desktop não iniciou ({}).", out.error_summary())),
        Err(err) => Err(err),
    }
}

/// Operação do Docker em andamento: uma por vez.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DockerTask {
    Pruning,
    Stopping,
    Compacting,
    Starting,
}

const TASK_BUSY: &str = "Outra etapa do Docker já está em andamento.";

#[derive(Default)]
pub struct DockerState {
    task: Mutex<Option<DockerTask>>,
    reading: Mutex<Option<DockerReading>>,
    last_prune: Mutex<Option<PruneResultView>>,
    last_compaction: Mutex<Option<CompactionView>>,
}

/// O estado da tela: a leitura e o que esta sessão já fez.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerStatusView {
    #[serde(flatten)]
    pub reading: DockerReading,
    pub task: Option<DockerTask>,
    pub last_prune: Option<PruneResultView>,
    pub last_compaction: Option<CompactionView>,
}

fn view_of(state: &DockerState, reading: DockerReading) -> DockerStatusView {
    DockerStatusView {
        reading,
        task: *lock(&state.task),
        last_prune: lock(&state.last_prune).clone(),
        last_compaction: lock(&state.last_compaction).clone(),
    }
}

fn read_fresh(state: &DockerState) -> DockerReading {
    let host = HostInfo::from_system();
    let reading = read_status(&system_runner(&host.install), &host, &SystemFiles);
    *lock(&state.reading) = Some(reading.clone());
    reading
}

/// Tela Docker (`fresh`) ou Painel (aceita a leitura do último minuto).
pub fn status(app: &AppHandle, fresh: bool) -> DockerStatusView {
    let state = app.state::<DockerState>();
    let cached = lock(&state.reading).clone().filter(|r| !fresh && now_ms() - r.read_at_ms < CACHE_MS);
    let reading = cached.unwrap_or_else(|| read_fresh(&state));
    view_of(&state, reading)
}

fn begin(state: &DockerState, task: DockerTask) -> Result<(), String> {
    let mut current = lock(&state.task);
    if current.is_some() {
        return Err(TASK_BUSY.to_string());
    }
    *current = Some(task);
    Ok(())
}

/// Termina a etapa: libera a trava, lê de novo e avisa as telas abertas.
fn finish(app: &AppHandle) -> DockerStatusView {
    let state = app.state::<DockerState>();
    // Lê antes de soltar a trava: quem consulta no meio vê a etapa rodando, não a leitura de antes.
    let reading = read_fresh(&state);
    *lock(&state.task) = None;
    let view = view_of(&state, reading);
    let _ = app.emit(UPDATED_EVENT, ());
    view
}

fn with_task<T>(app: &AppHandle, task: DockerTask, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let state = app.state::<DockerState>();
    begin(&state, task)?;
    let _ = app.emit(UPDATED_EVENT, ());
    let result = work();
    if result.is_err() {
        *lock(&state.task) = None;
        let _ = app.emit(UPDATED_EVENT, ());
    }
    result
}

/// "Limpar … dentro do Docker" confirmado no modal (AC-39).
pub fn prune(app: &AppHandle, options: &[PruneOption]) -> Result<DockerStatusView, String> {
    with_task(app, DockerTask::Pruning, || {
        let host = HostInfo::from_system();
        let disk = host.disk.as_ref().map(|d| d.path.clone());
        let result = run_prune(&system_runner(&host.install), options, disk.as_deref(), &SystemFiles)?;
        *lock(&app.state::<DockerState>().last_prune) = Some(result);
        Ok(finish(app))
    })
}

/// "Parar o Docker" confirmado no modal (AC-40).
pub fn stop(app: &AppHandle) -> Result<DockerStatusView, String> {
    with_task(app, DockerTask::Stopping, || {
        let host = HostInfo::from_system();
        let stopped = run_stop(&system_runner(&host.install), &host.distros, WSL_SETTLE);
        let view = finish(app);
        stopped.map(|()| view)
    })
}

/// "Compactar" confirmado no modal (AC-41): o resultado, inclusive a recusa do UAC, fica na tela.
pub fn compact(app: &AppHandle, is_plugged_in_confirmed: bool) -> Result<DockerStatusView, String> {
    with_task(app, DockerTask::Compacting, || {
        let state = app.state::<DockerState>();
        let reading = read_fresh(&state);
        let data_dir = app.state::<AppState>().data_dir().to_path_buf();
        let elevation = SystemElevation { data_dir: data_dir.clone() };
        let result = run_compaction(&reading, is_plugged_in_confirmed, &data_dir, &elevation, &SystemFiles)?;
        let gained = result.status == CompactionStatus::Done;
        *lock(&state.last_compaction) = Some(result);
        if gained {
            // A régua do C: mostra o ganho na hora.
            let _ = monitor::read_now(app);
        }
        Ok(finish(app))
    })
}

/// "Reiniciar o Docker" (AC-42) ou "Iniciar o Docker" quando o prune espera por ele.
pub fn start(app: &AppHandle) -> Result<DockerStatusView, String> {
    with_task(app, DockerTask::Starting, || {
        let host = HostInfo::from_system();
        let started = run_start(&system_runner(&host.install));
        let view = finish(app);
        started.map(|()| view)
    })
}

/// "Abrir o Docker Desktop" do guia (AC-43): o próprio app do Docker, onde fica a mudança de local.
pub fn open_desktop(app: &AppHandle) -> Result<(), String> {
    if lock(&app.state::<DockerState>().task).is_some() {
        return Err(TASK_BUSY.to_string());
    }
    let install = registry::docker_desktop();
    let dir = install.install_location.ok_or("A pasta do Docker Desktop não foi encontrada.")?;
    let exe = [dir.join("Docker Desktop.exe"), dir.join(r"resources\Docker Desktop.exe")]
        .into_iter()
        .find(|p| p.is_file())
        .ok_or("O Docker Desktop.exe não foi encontrado.")?;
    std::process::Command::new(&exe).spawn().map(|_| ()).map_err(|err| format!("Não foi possível abrir o Docker Desktop ({err})."))
}

/// Na abertura do app: confere uma compactação que ficou no diário (BR-19).
pub fn recover_on_start(app: &AppHandle) {
    let data_dir = app.state::<AppState>().data_dir().to_path_buf();
    if let Some(view) = recover_compaction(&data_dir, &SystemFiles) {
        *lock(&app.state::<DockerState>().last_compaction) = Some(view);
    }
}
