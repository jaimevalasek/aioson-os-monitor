//! Fluxo do Docker (AC-38 a AC-43): descoberta do disco com `settings-store.json` e registro de
//! fixture, contexto remoto bloqueado, comandos e ordem do prune por opção, aviso do par containers
//! e volumes, script do `diskpart` com caminho validado e a sequência da compactação.
mod common;

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use aioson_os_monitor_lib::batch::journal::{self, CompactionRecord};
use aioson_os_monitor_lib::docker::engine::{self, CommandOutput, CommandRunner, CommandSpec, PruneOption, Program, RunError};
use aioson_os_monitor_lib::docker::registry::{DesktopInstall, RegistryDistro};
use aioson_os_monitor_lib::docker::service::{self, CompactionStatus, EngineState, HostInfo};
use aioson_os_monitor_lib::docker::vhdx::{self, CompactionMethod, DiscoveryInput, VhdxFiles, VhdxLocation, VhdxSource};
use aioson_os_monitor_lib::docker::wsl;
use aioson_os_monitor_lib::i18n;
use aioson_os_monitor_lib::elevated::{self, ElevatedRequest, ElevatedResponse, ElevatedResult, ElevatedSender};
use common::Fixture;

const GB: u64 = 1_000_000_000;

const DF_LINES: &str = r#"{"Active":"7","Reclaimable":"22.09GB (63%)","Size":"34.97GB","TotalCount":"49","Type":"Images"}
{"Active":"8","Reclaimable":"729.5MB (66%)","Size":"1.099GB","TotalCount":"18","Type":"Containers"}
{"Active":"9","Reclaimable":"3.78GB (13%)","Size":"27.88GB","TotalCount":"42","Type":"Local Volumes"}
{"Active":"9","Reclaimable":"15.27GB","Size":"47.61GB","TotalCount":"391","Type":"Build Cache"}"#;

const DF_AFTER_LINES: &str = r#"{"Active":"7","Reclaimable":"0B (0%)","Size":"14.97GB","TotalCount":"7","Type":"Images"}
{"Active":"8","Reclaimable":"729.5MB (66%)","Size":"1.099GB","TotalCount":"18","Type":"Containers"}
{"Active":"9","Reclaimable":"3.78GB (13%)","Size":"27.88GB","TotalCount":"42","Type":"Local Volumes"}
{"Active":"9","Reclaimable":"0B","Size":"32.61GB","TotalCount":"9","Type":"Build Cache"}"#;

const DF_VERBOSE: &str = r#"{"Images":[
 {"Containers":"0","Repository":"<none>","Tag":"<none>","Size":"1.9GB","UniqueSize":"204.5MB"},
 {"Containers":"0","Repository":"localhost:5000/core","Tag":"bench","Size":"1.9GB","UniqueSize":"1.382GB"},
 {"Containers":"1","Repository":"postgres","Tag":"16","Size":"450MB","UniqueSize":"450MB"}],
 "Containers":[{"Names":"db","State":"running","Size":"20kB"},{"Names":"old-a","State":"exited","Size":"10.9MB"},{"Names":"old-b","State":"exited","Size":"346MB"}],
 "Volumes":[
 {"Name":"3b8fdc434008537046c6aa69de0f95920dbdffbead5cfdd20ec963d47c52c55d","Labels":"com.docker.volume.anonymous=","Links":"0","Size":"175.3MB"},
 {"Name":"8465b1b2f4a3b226bd8d0000000000000000000000000000000000000000abcd","Labels":"com.docker.volume.anonymous=","Links":"1","Size":"51.37MB"},
 {"Name":"pgdata","Labels":"com.docker.compose.volume=pgdata","Links":"0","Size":"2.113GB"}],
 "BuildCache":[{"ID":"a","InUse":"false","Size":"36.9kB"},{"ID":"b","InUse":"false","Size":"1GB"},{"ID":"c","InUse":"true","Size":"2GB"}]}"#;

const VERSION_LOCAL: &str = r#"{"Client":{"Version":"29.7.2","Context":"desktop-linux"},"Server":{"Platform":{"Name":"Docker Desktop 4.88.1 (237512)"},"Version":"29.7.2","Os":"linux"}}"#;
const VERSION_DOWN: &str = r#"{"Client":{"Version":"29.7.2","Context":"desktop-linux"},"Server":null}"#;
const CONTEXT_LOCAL: &str = r#"[{"Name":"desktop-linux","Metadata":{"Description":"Docker Desktop"},"Endpoints":{"docker":{"Host":"npipe:////./pipe/dockerDesktopLinuxEngine","SkipTLSVerify":false}}}]"#;
const CONTEXT_REMOTE: &str = r#"[{"Name":"build-server","Metadata":{},"Endpoints":{"docker":{"Host":"tcp://10.0.0.5:2376","SkipTLSVerify":false}}}]"#;

fn ok(stdout: &str) -> Result<CommandOutput, RunError> {
    Ok(CommandOutput { code: Some(0), stdout: stdout.to_string(), stderr: String::new() })
}

fn failed(code: i32, stderr: &str) -> Result<CommandOutput, RunError> {
    Ok(CommandOutput { code: Some(code), stdout: String::new(), stderr: stderr.to_string() })
}

type Respond = Box<dyn Fn(&CommandSpec) -> Result<CommandOutput, RunError> + Send + Sync>;

/// CLI simulada: responde por linha de comando e guarda cada chamada, na ordem.
struct FakeRunner {
    respond: Respond,
    calls: Mutex<Vec<CommandSpec>>,
}

impl FakeRunner {
    fn new(respond: impl Fn(&CommandSpec) -> Result<CommandOutput, RunError> + Send + Sync + 'static) -> Self {
        Self { respond: Box::new(respond), calls: Mutex::new(Vec::new()) }
    }

    fn lines(&self) -> Vec<String> {
        self.calls.lock().unwrap().iter().map(CommandSpec::display).collect()
    }
}

impl CommandRunner for FakeRunner {
    fn run(&self, spec: &CommandSpec) -> Result<CommandOutput, RunError> {
        self.calls.lock().unwrap().push(spec.clone());
        (self.respond)(spec)
    }
}

/// Docker Desktop local rodando, com o uso das fixtures; o `df` muda depois de um prune.
fn local_docker(running_distros: &'static str) -> FakeRunner {
    let pruned = AtomicBool::new(false);
    FakeRunner::new(move |spec| {
        let line = spec.display();
        match line.as_str() {
            l if l.ends_with("version --format \"{{json .}}\"") => ok(VERSION_LOCAL),
            "docker context inspect" => ok(CONTEXT_LOCAL),
            l if l.ends_with("system df --format \"{{json .}}\"") => ok(if pruned.load(Ordering::SeqCst) { DF_AFTER_LINES } else { DF_LINES }),
            l if l.ends_with("system df -v --format \"{{json .}}\"") => ok(DF_VERBOSE),
            l if l.ends_with("ps --format {{.Names}}") => ok("db\nweb\n"),
            l if l.contains(" prune ") => {
                pruned.store(true, Ordering::SeqCst);
                ok("Total reclaimed space: 1GB")
            }
            "wsl --list --running --quiet" => ok(running_distros),
            other => Err(RunError::Failed(format!("comando inesperado: {other}"))),
        }
    })
}

/// Arquivos simulados: tamanho, quem segura o disco e os scripts do diskpart gravados.
#[derive(Default)]
struct FakeFiles {
    sizes: Mutex<HashMap<PathBuf, u64>>,
    /// Outro processo (WSL) segura o arquivo.
    held_by_other: AtomicBool,
    /// Uma montagem nossa segura o arquivo.
    attached: AtomicBool,
    scripts: Mutex<Vec<String>>,
}

impl FakeFiles {
    fn with(path: &Path, size: u64) -> Self {
        let files = Self::default();
        files.sizes.lock().unwrap().insert(path.to_path_buf(), size);
        files
    }

    fn set_size(&self, path: &Path, size: u64) {
        self.sizes.lock().unwrap().insert(path.to_path_buf(), size);
    }
}

impl VhdxFiles for FakeFiles {
    fn size(&self, path: &Path) -> Option<u64> {
        self.sizes.lock().unwrap().get(path).copied()
    }

    fn is_free(&self, _path: &Path) -> bool {
        !self.held_by_other.load(Ordering::SeqCst) && !self.attached.load(Ordering::SeqCst)
    }

    fn write_script(&self, _path: &Path, text: &str) -> io::Result<()> {
        self.scripts.lock().unwrap().push(text.to_string());
        Ok(())
    }

    fn remove_script(&self, _path: &Path) {}
}

fn distro(name: &str, base: &str, vhd: Option<&str>) -> RegistryDistro {
    RegistryDistro { name: name.to_string(), base_path: base.to_string(), vhd_file_name: vhd.map(str::to_string) }
}

fn machine_distros() -> Vec<RegistryDistro> {
    vec![
        distro("Ubuntu", r"D:\WSL\Ubuntu", Some("ext4.vhdx")),
        distro("docker-desktop", r"\\?\C:\WSL\DockerDesktopData\main", Some("ext4.vhdx")),
        distro("aioson-crp-validation", "D:/WSL/aioson-crp-validation", Some("ext4.vhdx")),
        distro("Debian", r"C:\Users\dev\AppData\Local\Packages\Debian\LocalState", None),
    ]
}

const DISK: &str = r"C:\WSL\DockerDesktopData\disk\docker_data.vhdx";

fn host(install_version: Option<&str>) -> HostInfo {
    HostInfo {
        distros: machine_distros(),
        install: DesktopInstall { version: install_version.map(str::to_string), install_location: None },
        disk: Some(VhdxLocation { path: PathBuf::from(DISK), source: VhdxSource::Settings }),
    }
}

/// AC-38: o disco sai do `CustomWslDistroDir` do `settings-store.json`, não do caminho padrão.
#[test]
fn ac38_finds_the_disk_through_custom_wsl_distro_dir_before_the_default_place() {
    let fx = Fixture::new("docker-settings");
    let custom = fx.path(r"WSL\DockerDesktopData");
    let settings = serde_json::json!({ "AutoStart": false, "CustomWslDistroDir": custom.display().to_string(), "SettingsVersion": 45 });
    fx.text(r"Users\dev\AppData\Roaming\Docker\settings-store.json", &settings.to_string());
    fx.file(r"WSL\DockerDesktopData\disk\docker_data.vhdx", 4321);
    fx.file(r"Users\dev\AppData\Local\Docker\wsl\disk\docker_data.vhdx", 99);
    let (app_data, local) = (fx.path(r"Users\dev\AppData\Roaming"), fx.path(r"Users\dev\AppData\Local"));

    let found = vhdx::discover(&DiscoveryInput { app_data: &app_data, local_app_data: &local, docker_distro_base: None }).unwrap();
    assert_eq!(found, VhdxLocation { path: custom.join(r"disk\docker_data.vhdx"), source: VhdxSource::Settings });
}

/// AC-38: sem configuração, o `BasePath` da distro `docker-desktop` no registro `Lxss` acha o disco.
#[test]
fn ac38_falls_back_to_the_base_path_of_the_docker_desktop_distro_in_the_registry() {
    let fx = Fixture::new("docker-registry");
    fx.file(r"Docker\Data\disk\docker_data.vhdx", 777);
    fx.file(r"Users\dev\AppData\Local\Docker\wsl\disk\docker_data.vhdx", 99);
    let registry = vec![
        distro("Ubuntu", r"D:\WSL\Ubuntu", None),
        distro("docker-desktop", &format!(r"\\?\{}", fx.path(r"Docker\Data\main").display()), Some("ext4.vhdx")),
    ];
    let base = wsl::docker_distro_base(&registry).unwrap();
    assert_eq!(base, fx.path(r"Docker\Data\main"), "the \\\\?\\ prefix is stripped");
    let (app_data, local) = (fx.path(r"Users\dev\AppData\Roaming"), fx.path(r"Users\dev\AppData\Local"));

    let found = vhdx::discover(&DiscoveryInput { app_data: &app_data, local_app_data: &local, docker_distro_base: Some(&base) }).unwrap();
    assert_eq!(found, VhdxLocation { path: fx.path(r"Docker\Data\disk\docker_data.vhdx"), source: VhdxSource::Registry });

    // Sem configuração nem distro registrada, sobra o local padrão; sem nada, nenhum disco.
    let default = vhdx::discover(&DiscoveryInput { app_data: &app_data, local_app_data: &local, docker_distro_base: None }).unwrap();
    assert_eq!(default.source, VhdxSource::Default);
    let empty = Fixture::new("docker-nothing");
    let none = vhdx::discover(&DiscoveryInput { app_data: &empty.path("a"), local_app_data: &empty.path("b"), docker_distro_base: None });
    assert!(none.is_none());
}

/// AC-38: as distros WSL com o local de cada disco; a do C: ganha aviso e guia.
#[test]
fn ac38_lists_wsl_distros_with_the_disk_location_and_flags_the_ones_on_c() {
    let running = wsl::running_names("Ubuntu\r\ndocker-desktop\r\n", &machine_distros());
    assert_eq!(running, vec!["Ubuntu".to_string(), "docker-desktop".to_string()]);
    // A mensagem de "nenhuma em execução" nunca vira nome de distro, em qualquer idioma.
    assert!(wsl::running_names("Não há distribuições em execução.\r\n", &machine_distros()).is_empty());
    // wsl.exe sem WSL_UTF8 responde em UTF-16LE.
    let utf16: Vec<u8> = "Ubuntu\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(wsl::running_names(&engine::decode_output(&utf16), &machine_distros()), vec!["Ubuntu".to_string()]);

    let views = wsl::list(&machine_distros(), &running, |path| (path == Path::new(r"D:\WSL\Ubuntu\ext4.vhdx")).then_some(12 * GB));
    let names: Vec<&str> = views.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, vec!["Debian", "docker-desktop", "aioson-crp-validation", "Ubuntu"], "the ones on C: come first");
    let debian = &views[0];
    assert_eq!(debian.vhd_path, r"C:\Users\dev\AppData\Local\Packages\Debian\LocalState\ext4.vhdx");
    assert!(debian.is_on_c && !debian.is_running && !debian.is_docker);
    assert!(debian.move_hint.as_deref().unwrap().contains(r"wsl --manage Debian --move D:\WSL\Debian"));
    let docker = &views[1];
    assert_eq!(docker.vhd_path, r"C:\WSL\DockerDesktopData\main\ext4.vhdx");
    assert!(docker.is_on_c && docker.is_docker && docker.is_running && docker.move_hint.is_none(), "the Docker distro follows the Docker guide");
    assert_eq!(views[2].vhd_path, r"D:\WSL\aioson-crp-validation\ext4.vhdx");
    let ubuntu = &views[3];
    assert!(!ubuntu.is_on_c && ubuntu.is_running && ubuntu.move_hint.is_none());
    assert_eq!(ubuntu.size_bytes, Some(12 * GB));
}

/// AC-38, AC-39: engine local mede o uso real e oferece as opções do prune com os padrões.
#[test]
fn ac38_local_docker_desktop_reads_the_real_usage_and_the_prune_options() {
    let runner = local_docker("Ubuntu\ndocker-desktop\n");
    let files = FakeFiles::with(Path::new(DISK), 127_055_953_920);
    let reading = service::read_status(&runner, &host(Some("4.88.1")), &files);

    assert_eq!(reading.engine, EngineState::Running);
    assert_eq!(reading.prune_blocked, None);
    assert_eq!(reading.context.as_ref().unwrap().name, "desktop-linux");
    let disk = reading.disk.as_ref().unwrap();
    assert_eq!((disk.path.as_str(), disk.size_bytes, disk.is_on_c), (DISK, Some(127_055_953_920), true));
    let usage = reading.usage.unwrap();
    assert_eq!(usage.images.size_bytes, 34_970_000_000);
    assert_eq!(usage.build_cache.reclaimable_bytes, 15_270_000_000);
    assert_eq!(usage.total_bytes(), 34_970_000_000 + 1_099_000_000 + 27_880_000_000 + 47_610_000_000);
    assert_eq!(reading.running_containers, vec!["db".to_string(), "web".to_string()]);
    assert_eq!(reading.running_distros, vec!["Ubuntu".to_string(), "docker-desktop".to_string()]);
    assert_eq!(reading.compact_blocked.as_deref(), Some("Pare o Docker no passo 2 antes de compactar."));

    // AC-39: cache de build e imagens órfãs marcados; o resto desmarcado e com aviso; nada de volume nomeado.
    let options: Vec<(PruneOption, bool, bool, u64)> =
        reading.prune_options.iter().map(|o| (o.id, o.is_default, o.warning.is_some(), o.estimated_bytes)).collect();
    assert_eq!(
        options,
        vec![
            (PruneOption::BuildCache, true, false, 15_270_000_000),
            (PruneOption::DanglingImages, true, false, 204_500_000),
            (PruneOption::UnusedImages, false, true, 22_090_000_000),
            (PruneOption::StoppedContainers, false, true, 729_500_000),
            (PruneOption::AnonymousVolumes, false, true, 175_300_000),
        ]
    );
    let hints: Vec<&str> = reading.prune_options.iter().map(|o| o.hint.as_str()).collect();
    assert_eq!(hints[3], "2 de 3 parados");
    assert!(hints[4].starts_with("1 volume;"), "only the unused anonymous volume counts: {}", hints[4]);
    assert!(!reading.prune_options.iter().any(|o| o.label.contains("nomead")), "named volumes never appear");
}

/// AC-38 (BR-18): contexto que não é o engine local bloqueia o prune com a explicação.
#[test]
fn ac38_br18_a_remote_context_blocks_the_prune_with_the_explanation() {
    let runner = FakeRunner::new(|spec| match spec.display().as_str() {
        "docker version --format \"{{json .}}\"" => ok(r#"{"Client":{},"Server":{"Platform":{"Name":"Docker Engine - Community"},"Os":"linux"}}"#),
        "docker context inspect" => ok(CONTEXT_REMOTE),
        "docker --context desktop-linux ps --format {{.Names}}" => ok("db\n"),
        "wsl --list --running --quiet" => ok(""),
        other => Err(RunError::Failed(format!("comando inesperado: {other}"))),
    });
    let reading = service::read_status(&runner, &host(Some("4.88.1")), &FakeFiles::with(Path::new(DISK), 10 * GB));
    let blocked = reading.prune_blocked.expect("prune blocked");
    assert!(blocked.contains("build-server") && blocked.contains("tcp://10.0.0.5:2376"), "{blocked}");
    assert!(blocked.contains("docker context use desktop-linux"), "{blocked}");
    assert!(reading.prune_options.is_empty() && reading.usage.is_none());
    assert!(!runner.lines().iter().any(|l| l.contains("system df")), "the remote engine is never measured");
    assert_eq!(reading.running_containers, vec!["db".to_string()], "containers that stop are the local ones");

    // O prune também recusa no momento de rodar, sem nenhum comando de prune.
    let refused = service::run_prune(&runner, &[PruneOption::BuildCache], None, &FakeFiles::default()).unwrap_err();
    assert!(refused.contains("build-server"), "{refused}");
    assert!(!runner.lines().iter().any(|l| l.contains("prune")));

    // Engine Windows do Docker Desktop: também bloqueado.
    let windows = engine::EngineVersion { platform: Some("Docker Desktop 4.88.1 (237512)".into()), server_os: Some("windows".into()) };
    let ctx = engine::parse_context(CONTEXT_LOCAL).unwrap();
    assert!(engine::context_refusal(&ctx, &windows).unwrap().contains("containers Windows"));
}

/// AC-38 (BR-13): sem Docker instalado ou rodando, a tela explica o estado.
#[test]
fn ac38_br13_docker_stopped_or_missing_explains_the_state_and_blocks_the_prune() {
    let stopped = FakeRunner::new(|spec| match spec.display().as_str() {
        "docker version --format \"{{json .}}\"" => Ok(CommandOutput { code: Some(1), stdout: VERSION_DOWN.to_string(), stderr: "error during connect".into() }),
        "docker context inspect" => ok(CONTEXT_LOCAL),
        "docker desktop status --format json" => ok(r#"{"SessionID":"x","Status":"stopped"}"#),
        "wsl --list --running --quiet" => ok(""),
        other => Err(RunError::Failed(format!("comando inesperado: {other}"))),
    });
    let files = FakeFiles::with(Path::new(DISK), 10 * GB);
    let reading = service::read_status(&stopped, &host(Some("4.88.1")), &files);
    assert_eq!(reading.engine, EngineState::Stopped);
    assert!(reading.engine_note.unwrap().contains("está parado"));
    assert!(reading.prune_blocked.unwrap().contains("precisa dele rodando"));
    assert_eq!(reading.compact_blocked, None, "stopped Docker, no distro running and the file free: compaction may run");

    // `docker desktop stop` fecha o app todo: sem JSON, o CLI sai com 1 e pergunta se ele está rodando.
    let closed = FakeRunner::new(|spec| match spec.display().as_str() {
        "docker version --format \"{{json .}}\"" => Ok(CommandOutput {
            code: Some(1),
            stdout: VERSION_DOWN.to_string(),
            stderr: "failed to connect to the docker API at npipe:////./pipe/dockerDesktopLinuxEngine; open //./pipe/dockerDesktopLinuxEngine: The system cannot find the file specified.".into(),
        }),
        "docker context inspect" => ok(CONTEXT_LOCAL),
        "docker desktop status --format json" => failed(1, "Could not retrieve status. Is Docker Desktop running?\nYou can start Docker Desktop by running 'docker desktop start'."),
        "wsl --list --running --quiet" => ok(""),
        other => Err(RunError::Failed(format!("comando inesperado: {other}"))),
    });
    let reading = service::read_status(&closed, &host(Some("4.88.1")), &files);
    assert_eq!(reading.engine, EngineState::Stopped, "Docker Desktop closed is stopped, not an engine that does not answer");
    assert_eq!(reading.compact_blocked, None);

    let missing = FakeRunner::new(|spec| match spec.program {
        Program::Docker => Err(RunError::CliMissing),
        _ => ok(""),
    });
    let mut no_docker = host(None);
    no_docker.disk = None;
    let reading = service::read_status(&missing, &no_docker, &FakeFiles::default());
    assert_eq!(reading.engine, EngineState::NotInstalled);
    assert!(reading.engine_note.unwrap().contains("não está instalado"));
    assert!(reading.disk.is_none());
    assert_eq!(reading.compact_blocked.as_deref(), Some("O disco do Docker não foi encontrado."));
}

/// AC-38 (BR-13): Docker Desktop aberto com o engine sem responder.
#[test]
fn ac38_br13_docker_desktop_open_with_an_engine_that_does_not_answer_says_so() {
    let hung = FakeRunner::new(|spec| match spec.display().as_str() {
        "docker version --format \"{{json .}}\"" => Err(RunError::TimedOut { command: "docker version".into(), secs: 20 }),
        "docker context inspect" => ok(CONTEXT_LOCAL),
        "docker desktop status --format json" => ok(r#"{"Status":"running"}"#),
        "wsl --list --running --quiet" => ok("docker-desktop
"),
        other => Err(RunError::Failed(format!("comando inesperado: {other}"))),
    });
    let reading = service::read_status(&hung, &host(Some("4.88.1")), &FakeFiles::with(Path::new(DISK), 10 * GB));
    assert_eq!(reading.engine, EngineState::Unreachable);
    assert!(reading.engine_note.unwrap().contains("não respondeu (sem resposta em 20 s)"));
    assert!(reading.prune_blocked.is_some());
    assert!(reading.compact_blocked.unwrap().contains("passo 2"), "an engine that does not answer still holds the disk");
}

/// AC-39: comandos e ordem por opção; volumes anônimos antes dos containers.
#[test]
fn ac39_prune_commands_and_order_follow_each_option() {
    let lines = |options: &[PruneOption]| engine::prune_commands(options, "desktop-linux").iter().map(CommandSpec::display).collect::<Vec<_>>();
    let all = [
        PruneOption::BuildCache,
        PruneOption::DanglingImages,
        PruneOption::UnusedImages,
        PruneOption::StoppedContainers,
        PruneOption::AnonymousVolumes,
    ];
    assert_eq!(
        lines(&all),
        vec![
            "docker --context desktop-linux volume prune --force --filter label=com.docker.volume.anonymous",
            "docker --context desktop-linux container prune --force",
            "docker --context desktop-linux image prune --all --force",
            "docker --context desktop-linux builder prune --force",
        ],
        "anonymous volumes before containers; all unused images already include the dangling ones"
    );
    assert_eq!(
        lines(&[PruneOption::DanglingImages, PruneOption::BuildCache]),
        vec!["docker --context desktop-linux image prune --force", "docker --context desktop-linux builder prune --force"]
    );
    assert_eq!(
        lines(&[PruneOption::StoppedContainers, PruneOption::AnonymousVolumes]),
        vec![
            "docker --context desktop-linux volume prune --force --filter label=com.docker.volume.anonymous",
            "docker --context desktop-linux container prune --force",
        ]
    );
    assert!(lines(&[]).is_empty());
    assert!(!lines(&all).iter().any(|l| l.contains("volume prune --all") || l.contains("-a ")), "named volumes are never pruned");
}

/// AC-39: marcar containers e volumes juntos avisa da perda de dados de bancos.
#[test]
fn ac39_checking_containers_and_volumes_together_warns_about_database_data() {
    let warning = i18n::t(engine::PAIR_WARNING);
    assert!(warning.contains("dados de bancos") && warning.contains("sem volume nomeado") && warning.contains("se perdem"));
    assert!(warning.contains("volumes antes dos containers"));
    let reading = service::read_status(&local_docker(""), &host(Some("4.88.1")), &FakeFiles::with(Path::new(DISK), 10 * GB));
    assert_eq!(reading.pair_warning, warning);
}

/// AC-39: só as opções confirmadas rodam; o resultado é o espaço liberado dentro do disco.
#[test]
fn ac39_prune_runs_only_the_confirmed_options_and_measures_the_space_freed_inside_the_disk() {
    let runner = local_docker("");
    let files = FakeFiles::with(Path::new(DISK), 127 * GB);
    let result = service::run_prune(&runner, &[PruneOption::BuildCache, PruneOption::UnusedImages], Some(Path::new(DISK)), &files).unwrap();
    let pruned: Vec<String> = runner.lines().into_iter().filter(|l| l.contains(" prune ")).collect();
    assert_eq!(
        pruned,
        vec!["docker --context desktop-linux image prune --all --force", "docker --context desktop-linux builder prune --force"]
    );
    assert_eq!(result.freed_bytes, Some((34_970_000_000 - 14_970_000_000) + (47_610_000_000 - 32_610_000_000)));
    assert_eq!(result.disk_bytes, Some(127 * GB), "C: has not changed yet: the vhdx keeps its size");
    assert!(result.steps.iter().all(|s| s.error.is_none()));
    assert!(service::run_prune(&runner, &[], None, &files).is_err(), "nothing checked, nothing runs");
}

/// AC-40: parar roda `docker desktop stop` e `wsl --shutdown` e confere que nada ficou rodando.
#[test]
fn ac40_stop_runs_docker_desktop_stop_then_wsl_shutdown_and_checks_nothing_runs() {
    let runner = FakeRunner::new(|spec| match spec.display().as_str() {
        "docker desktop stop --timeout 220" | "wsl --shutdown" | "wsl --list --running --quiet" => ok(""),
        other => Err(RunError::Failed(format!("comando inesperado: {other}"))),
    });
    service::run_stop(&runner, &machine_distros(), Duration::ZERO).unwrap();
    assert_eq!(runner.lines(), vec!["docker desktop stop --timeout 220", "wsl --shutdown", "wsl --list --running --quiet"]);

    // A limpeza do Docker Desktop fechando religa o Ubuntu uma vez: o app desliga o WSL de novo.
    let checks = AtomicUsize::new(0);
    let comes_back = FakeRunner::new(move |spec| match spec.display().as_str() {
        "wsl --list --running --quiet" if checks.fetch_add(1, Ordering::SeqCst) == 0 => ok("Ubuntu\n"),
        _ => ok(""),
    });
    service::run_stop(&comes_back, &machine_distros(), Duration::ZERO).unwrap();
    assert_eq!(comes_back.lines().iter().filter(|l| *l == "wsl --shutdown").count(), 2);

    let stubborn = FakeRunner::new(|spec| match spec.display().as_str() {
        "wsl --list --running --quiet" => ok("Ubuntu\n"),
        _ => ok(""),
    });
    assert!(service::run_stop(&stubborn, &machine_distros(), Duration::ZERO).unwrap_err().contains("ainda rodando: Ubuntu"));
    assert_eq!(stubborn.lines().iter().filter(|l| *l == "wsl --shutdown").count(), 3, "gives up after three rounds");
}

/// AC-42: reiniciar roda `docker desktop start`; a falha volta com o motivo.
#[test]
fn ac42_restart_runs_docker_desktop_start() {
    let runner = FakeRunner::new(|spec| match spec.display().as_str() {
        "docker desktop start --timeout 340" => ok(""),
        other => Err(RunError::Failed(format!("comando inesperado: {other}"))),
    });
    service::run_start(&runner).unwrap();
    assert_eq!(runner.lines(), vec!["docker desktop start --timeout 340"]);
    let failing = FakeRunner::new(|_| failed(1, "Docker Desktop failed to start"));
    assert!(service::run_start(&failing).unwrap_err().contains("failed to start"));
}

/// AC-41: pré-condições da compactação.
#[test]
fn ac41_compaction_only_runs_with_docker_stopped_no_distro_running_and_the_file_free() {
    let disk = Path::new(DISK);
    let free = |_: &Path| true;
    assert!(service::compact_refusal(EngineState::Running, &[], Some(disk), free).unwrap().contains("passo 2"));
    let distros = vec!["Ubuntu".to_string()];
    assert!(service::compact_refusal(EngineState::Stopped, &distros, Some(disk), free).unwrap().contains("Ubuntu"));
    assert_eq!(
        service::compact_refusal(EngineState::Stopped, &[], Some(disk), |_| false).as_deref(),
        Some("O disco virtual está em uso. Pare o Docker e o WSL no passo 2 e tente de novo.")
    );
    assert_eq!(service::compact_refusal(EngineState::Stopped, &[], Some(disk), free), None);
    assert!(service::compact_refusal(EngineState::Stopped, &[], None, free).is_some());
}

/// AC-41: script do `diskpart` com caminho validado; o PowerShell recebe o caminho só pelo ambiente.
#[test]
fn ac41_diskpart_script_quotes_the_validated_path_and_refuses_unsafe_paths() {
    assert_eq!(
        vhdx::diskpart_compact_script(Path::new(DISK)).unwrap(),
        "select vdisk file=\"C:\\WSL\\DockerDesktopData\\disk\\docker_data.vhdx\"\r\nattach vdisk readonly\r\ncompact vdisk\r\ndetach vdisk\r\n"
    );
    assert_eq!(
        vhdx::diskpart_detach_script(Path::new(DISK)).unwrap(),
        "select vdisk file=\"C:\\WSL\\DockerDesktopData\\disk\\docker_data.vhdx\"\r\ndetach vdisk\r\n"
    );
    for unsafe_path in [r#"C:\WSL\a"b\docker_data.vhdx"#, "C:\\WSL\\x\r\ncompact vdisk\\docker_data.vhdx", r"C:\Usuários\José\docker_data.vhdx", r"WSL\docker_data.vhdx"] {
        assert!(vhdx::diskpart_compact_script(Path::new(unsafe_path)).is_err(), "{unsafe_path:?} must be refused");
    }
    // O PowerShell recebe o caminho só pela variável de ambiente; o script não muda com ele.
    let spec = vhdx::optimize_spec(Path::new(DISK));
    assert_eq!(spec.program, Program::PowerShell);
    assert_eq!(spec.env, vec![(vhdx::VHDX_ENV.to_string(), DISK.to_string())]);
    assert!(!spec.args.iter().any(|a| a.contains("DockerDesktopData")));
    let script = spec.args.last().unwrap();
    assert!(script.contains("Mount-VHD -Path $p -ReadOnly -NoDriveLetter") && script.contains("Optimize-VHD -Path $p -Mode Full") && script.contains("Dismount-VHD"));
}

/// AC-41 (RULE-09): o processo elevado só compacta o disco que ele mesmo descobre.
#[test]
fn ac41_the_elevated_process_compacts_only_the_docker_disk_it_discovers_again() {
    let fx = Fixture::new("docker-elevated");
    let disk = fx.file(r"WSL\DockerDesktopData\disk\docker_data.vhdx", 100);
    let other = fx.file(r"WSL\Other\disk\docker_data.vhdx", 100);
    let wrong_name = fx.file(r"WSL\DockerDesktopData\disk\other.vhdx", 100);
    assert!(vhdx::validate_target(&disk, Some(&disk)).is_ok());
    assert!(vhdx::validate_target(&other, Some(&disk)).unwrap_err().contains("não confere"));
    assert!(vhdx::validate_target(&wrong_name, Some(&wrong_name)).is_err());
    assert!(vhdx::validate_target(&disk, None).is_err());
    let dotted = fx.path(r"WSL\Other\..\DockerDesktopData\disk\docker_data.vhdx");
    assert!(vhdx::validate_target(&dotted, Some(&disk)).is_err());
    assert!(vhdx::validate_target(Path::new(r"WSL\docker_data.vhdx"), Some(&disk)).is_err());

    let request = elevated::parse_request(&format!(r#"{{"operation":"compact-vhdx","entries":[{:?}]}}"#, disk.display().to_string())).unwrap();
    assert_eq!(request, ElevatedRequest::compact_vhdx(disk.clone()));
    // A operação de compactação nunca apaga entradas pelo caminho da limpeza do Windows.
    assert!(elevated::validate_entries(&request, &fx.path("Windows")).is_err());
    let two = ElevatedRequest { entries: vec![disk.clone(), disk.clone()], ..request.clone() };
    let runner = FakeRunner::new(|_| ok(""));
    let refused = elevated::execute_compaction(&two, Some(&disk), &fx.base, &runner, &FakeFiles::with(&disk, 100));
    assert!(refused.error.unwrap().contains("exatamente um disco"));
    let mismatch = elevated::execute_compaction(&ElevatedRequest::compact_vhdx(other), Some(&disk), &fx.base, &runner, &FakeFiles::default());
    assert!(mismatch.error.is_some() && mismatch.compaction.is_none());
    assert!(runner.lines().is_empty(), "a refused request runs nothing");
}

/// AC-41: desanexa o disco mesmo com erro no `Optimize-VHD`.
#[test]
fn ac41_optimize_vhd_failure_still_detaches_the_disk_and_reports_the_error() {
    let disk = PathBuf::from(DISK);
    let files = std::sync::Arc::new(FakeFiles::with(&disk, 118 * GB));
    let shared = files.clone();
    // O script monta e falha no Optimize-VHD sem conseguir desmontar; o Dismount-VHD seguinte solta.
    let runner = FakeRunner::new(move |spec| {
        let script = spec.args.last().cloned().unwrap_or_default();
        if script.contains("Optimize-VHD") {
            shared.attached.store(true, Ordering::SeqCst);
            return failed(11, "The system failed to compact the virtual disk.");
        }
        if script.contains("Dismount-VHD") {
            shared.attached.store(false, Ordering::SeqCst);
            return ok("");
        }
        Err(RunError::Failed(format!("comando inesperado: {}", spec.display())))
    });
    let report = vhdx::compact(&disk, Path::new(r"C:\data"), &runner, files.as_ref());
    assert!(report.is_detached);
    assert_eq!(report.method, Some(CompactionMethod::OptimizeVhd));
    assert!(report.error.unwrap().contains("failed to compact"));
    assert_eq!((report.before_bytes, report.after_bytes), (Some(118 * GB), Some(118 * GB)));
    assert_eq!(runner.calls.lock().unwrap().len(), 2, "optimize, then the forced dismount");
}

/// AC-41: sem Hyper-V, `diskpart compact vdisk`, com o tamanho antes e depois.
#[test]
fn ac41_without_hyper_v_the_diskpart_path_compacts_and_detaches() {
    let disk = PathBuf::from(DISK);
    let files = std::sync::Arc::new(FakeFiles::with(&disk, 118 * GB));
    let shared = files.clone();
    let runner = FakeRunner::new(move |spec| match spec.program {
        Program::PowerShell => failed(vhdx::MOUNT_FAILED, "The term 'Mount-VHD' is not recognized"),
        Program::Diskpart => {
            shared.set_size(Path::new(DISK), 80 * GB);
            ok("")
        }
        _ => Err(RunError::Failed(format!("comando inesperado: {}", spec.display()))),
    });
    let report = vhdx::compact(&disk, Path::new(r"C:\data"), &runner, files.as_ref());
    assert_eq!(report.error, None);
    assert_eq!(report.method, Some(CompactionMethod::Diskpart));
    assert!(report.is_detached);
    assert_eq!((report.before_bytes, report.after_bytes), (Some(118 * GB), Some(80 * GB)));
    assert_eq!(files.scripts.lock().unwrap().as_slice(), [vhdx::diskpart_compact_script(&disk).unwrap()]);
    let lines = runner.lines();
    assert_eq!(lines[1], r"diskpart /s C:\data\aioson-os-monitor-diskpart-compact.txt");
}

/// AC-41: disco preso pelo WSL não é tocado.
#[test]
fn ac41_a_disk_held_by_wsl_is_never_touched() {
    let disk = PathBuf::from(DISK);
    let files = FakeFiles::with(&disk, 118 * GB);
    files.held_by_other.store(true, Ordering::SeqCst);
    let runner = FakeRunner::new(|_| ok(""));
    let report = vhdx::compact(&disk, Path::new(r"C:\data"), &runner, &files);
    assert_eq!(report.error.as_deref(), Some("O disco virtual está em uso. Pare o Docker e o WSL no passo 2 e tente de novo."));
    assert!(runner.lines().is_empty());
}

/// UAC simulado: confere que o passo já está no diário quando a elevação é pedida.
struct FakeElevator {
    data_dir: PathBuf,
    response: ElevatedResponse,
    saw_journal: AtomicBool,
}

impl ElevatedSender for FakeElevator {
    fn send(&self, request: &ElevatedRequest) -> ElevatedResponse {
        assert_eq!(request, &ElevatedRequest::compact_vhdx(PathBuf::from(DISK)));
        self.saw_journal.store(journal::read_compaction(&self.data_dir).is_some(), Ordering::SeqCst);
        self.response.clone()
    }
}

fn stopped_reading() -> service::DockerReading {
    let runner = FakeRunner::new(|spec| match spec.display().as_str() {
        "docker version --format \"{{json .}}\"" => Ok(CommandOutput { code: Some(1), stdout: VERSION_DOWN.to_string(), stderr: String::new() }),
        "docker context inspect" => ok(CONTEXT_LOCAL),
        "docker desktop status --format json" => ok(r#"{"Status":"stopped"}"#),
        _ => ok(""),
    });
    service::read_status(&runner, &host(Some("4.88.1")), &FakeFiles::with(Path::new(DISK), 118 * GB))
}

/// AC-41 (BR-12): recusar o UAC vira "Permissão de administrador recusada"; o passo é gravado antes.
#[test]
fn ac41_refusing_the_uac_shows_the_refusal_and_leaves_no_step_in_the_journal() {
    let fx = Fixture::new("docker-uac");
    let data_dir = fx.dir("data");
    let elevator = FakeElevator { data_dir: data_dir.clone(), response: ElevatedResponse::Refused, saw_journal: AtomicBool::new(false) };
    let files = FakeFiles::with(Path::new(DISK), 118 * GB);
    let reading = stopped_reading();

    assert!(service::run_compaction(&reading, false, &data_dir, &elevator, &files).unwrap_err().contains("tomada"));
    assert!(!elevator.saw_journal.load(Ordering::SeqCst), "without the plugged-in confirmation nothing is asked");

    let view = service::run_compaction(&reading, true, &data_dir, &elevator, &files).unwrap();
    assert!(elevator.saw_journal.load(Ordering::SeqCst), "the step is on disk before the UAC prompt");
    assert_eq!(view.status, CompactionStatus::Refused);
    assert_eq!(view.error.as_deref(), Some("Permissão de administrador recusada"));
    assert!(journal::read_compaction(&data_dir).is_none());
}

/// AC-41: compactação aceita mostra o tamanho antes e depois.
#[test]
fn ac41_an_accepted_compaction_shows_the_size_before_and_after() {
    let fx = Fixture::new("docker-compact");
    let data_dir = fx.dir("data");
    let report = vhdx::CompactionReport {
        path: DISK.to_string(),
        before_bytes: Some(127_055_953_920),
        after_bytes: Some(90 * GB),
        method: Some(CompactionMethod::OptimizeVhd),
        is_detached: true,
        error: None,
    };
    let result = ElevatedResult { error: None, entries: Vec::new(), compaction: Some(report) };
    let elevator = FakeElevator { data_dir: data_dir.clone(), response: ElevatedResponse::Finished(result), saw_journal: AtomicBool::new(false) };
    let view = service::run_compaction(&stopped_reading(), true, &data_dir, &elevator, &FakeFiles::with(Path::new(DISK), 127_055_953_920)).unwrap();
    assert_eq!(view.status, CompactionStatus::Done);
    assert_eq!((view.before_bytes, view.after_bytes), (Some(127_055_953_920), Some(90 * GB)));
    assert!(view.is_detached && view.error.is_none());
}

/// AC-41 (BR-19): ao reabrir, confere que o disco foi desanexado e mostra o resultado.
#[test]
fn ac41_br19_reopening_after_an_interrupted_compaction_checks_the_disk_and_shows_the_result() {
    let fx = Fixture::new("docker-recover");
    let data_dir = fx.dir("data");
    journal::write_compaction(&data_dir, &CompactionRecord { path: PathBuf::from(DISK), started_at_ms: 1_000, before_bytes: Some(118 * GB) }).unwrap();
    let left = ElevatedResult {
        error: None,
        entries: Vec::new(),
        compaction: Some(vhdx::CompactionReport {
            path: DISK.to_string(),
            before_bytes: Some(118 * GB),
            after_bytes: Some(80 * GB),
            method: Some(CompactionMethod::Diskpart),
            is_detached: true,
            error: None,
        }),
    };
    fs::write(data_dir.join("elevated-compact-vhdx.result.json"), serde_json::to_string(&left).unwrap()).unwrap();
    let files = FakeFiles::with(Path::new(DISK), 80 * GB);

    let view = service::recover_compaction(&data_dir, &files).unwrap();
    assert_eq!(view.status, CompactionStatus::Recovered);
    assert_eq!((view.before_bytes, view.after_bytes), (Some(118 * GB), Some(80 * GB)));
    assert_eq!(view.method, Some(CompactionMethod::Diskpart));
    assert!(view.is_detached && view.error.is_none());
    assert!(journal::read_compaction(&data_dir).is_none() && !data_dir.join("elevated-compact-vhdx.result.json").exists());
    assert!(service::recover_compaction(&data_dir, &files).is_none(), "shown once");

    // Sem resultado e com o disco ainda preso: a tela diz que ele continua em uso.
    journal::write_compaction(&data_dir, &CompactionRecord { path: PathBuf::from(DISK), started_at_ms: 2_000, before_bytes: Some(118 * GB) }).unwrap();
    files.attached.store(true, Ordering::SeqCst);
    let held = service::recover_compaction(&data_dir, &files).unwrap();
    assert!(!held.is_detached && held.error.unwrap().contains("continua em uso"));
}

/// AC-43: abaixo da 4.98.0 o guia pede para atualizar; depois da mudança o disco não está no C:.
#[test]
fn ac43_the_move_guide_asks_to_update_below_docker_desktop_4_98_0() {
    assert_eq!(engine::version_at_least("4.88.1", engine::MOVE_MIN_VERSION), Some(false));
    assert_eq!(engine::version_at_least("4.98.0", engine::MOVE_MIN_VERSION), Some(true));
    assert_eq!(engine::version_at_least("4.101.0", engine::MOVE_MIN_VERSION), Some(true));
    assert_eq!(engine::version_at_least("5.0", engine::MOVE_MIN_VERSION), Some(true));
    assert_eq!(engine::version_at_least("dev", engine::MOVE_MIN_VERSION), None);

    let old = service::read_status(&local_docker(""), &host(Some("4.88.1")), &FakeFiles::with(Path::new(DISK), GB));
    assert!(old.move_needs_update);
    assert_eq!(old.desktop_version.as_deref(), Some("4.88.1"));
    let new = service::read_status(&local_docker(""), &host(Some("4.101.0")), &FakeFiles::with(Path::new(DISK), GB));
    assert!(!new.move_needs_update);
    // Sem a chave do registro, a versão vem do engine.
    let from_engine = service::read_status(&local_docker(""), &host(None), &FakeFiles::with(Path::new(DISK), GB));
    assert_eq!(from_engine.desktop_version.as_deref(), Some("4.88.1"));

    // Depois da mudança, o disco no D: não conta como no C:.
    let mut moved = host(Some("4.101.0"));
    moved.disk = Some(VhdxLocation { path: PathBuf::from(r"D:\Docker\disk\docker_data.vhdx"), source: VhdxSource::Settings });
    let reading = service::read_status(&local_docker(""), &moved, &FakeFiles::default());
    assert!(!reading.disk.unwrap().is_on_c);
}

#[test]
fn docker_sizes_are_read_in_decimal_units_as_the_cli_prints_them() {
    assert_eq!(engine::parse_size("22.09GB (63%)"), 22_090_000_000);
    assert_eq!(engine::parse_size("36.9kB"), 36_900);
    assert_eq!(engine::parse_size("729.5MB"), 729_500_000);
    assert_eq!(engine::parse_size("0B"), 0);
    assert_eq!(engine::parse_size("N/A"), 0);
    assert_eq!(engine::parse_size("1.5GiB"), 1_610_612_736);
}

/// Sonda só de leitura na máquina real: `cargo test --test docker_flow -- --ignored --nocapture`.
#[test]
#[ignore]
fn real_machine_docker_status_probe() {
    let host = HostInfo::from_system();
    let started = std::time::Instant::now();
    let reading = service::read_status(&service::system_runner(&host.install), &host, &vhdx::SystemFiles);
    println!("read in {:?}", started.elapsed());
    println!("{}", serde_json::to_string_pretty(&reading).unwrap());
}

// ---------- app-i18n: o tempo esgotado é uma variante de erro (AC-app-i18n-17, RULE-app-i18n-07) ----------

/// Docker Desktop aberto; o `docker version` falha com o erro dado.
fn version_fails_with(error: RunError) -> FakeRunner {
    FakeRunner::new(move |spec| match spec.display().as_str() {
        "docker version --format \"{{json .}}\"" => Err(error.clone()),
        "docker context inspect" => ok(CONTEXT_LOCAL),
        "docker desktop status --format json" => ok(r#"{"Status":"running"}"#),
        "wsl --list --running --quiet" => ok("docker-desktop\n"),
        other => Err(RunError::Failed(format!("comando inesperado: {other}"))),
    })
}

#[test]
fn ac_app_i18n_17_in_english_the_docker_timeout_note_comes_from_the_error_variant() {
    let timed_out = version_fails_with(RunError::TimedOut { command: "docker version".into(), secs: 20 });
    let reading = i18n::with_language("en", || service::read_status(&timed_out, &host(Some("4.88.1")), &FakeFiles::with(Path::new(DISK), 10 * GB)));
    assert_eq!(reading.engine, EngineState::Unreachable);
    let note = reading.engine_note.unwrap();
    assert!(note.contains("20 s") && !note.contains("docker version"), "the timeout's own note, not the raw error: {note}");
}

#[test]
fn ac_app_i18n_17_an_ordinary_failure_mentioning_passou_de_is_not_taken_for_a_timeout() {
    let failed = version_fails_with(RunError::Failed("docker version passou de um pipe fechado".into()));
    let reading = service::read_status(&failed, &host(Some("4.88.1")), &FakeFiles::with(Path::new(DISK), 10 * GB));
    let note = reading.engine_note.unwrap();
    assert!(note.contains("passou de um pipe fechado"), "the failure keeps its own text: {note}");
    assert!(!note.contains("sem resposta"), "{note}");
}

#[test]
fn ac_app_i18n_17_a_missing_docker_cli_is_recognized_by_its_variant_in_english() {
    let missing = FakeRunner::new(|spec| match spec.program {
        Program::Docker => Err(RunError::CliMissing),
        _ => ok(""),
    });
    let mut no_docker = host(None);
    no_docker.disk = None;
    let reading = i18n::with_language("en", || service::read_status(&missing, &no_docker, &FakeFiles::default()));
    assert_eq!(reading.engine, EngineState::NotInstalled);
}

// ---------- app-i18n: textos do Docker no idioma em uso (AC-app-i18n-06) ----------

#[test]
fn ac_app_i18n_06_in_english_the_local_reading_shows_english_prune_options_and_refusals() {
    let reading = i18n::with_language("en", || {
        service::read_status(&local_docker("Ubuntu\n"), &host(Some("4.88.1")), &FakeFiles::with(Path::new(DISK), 10 * GB))
    });
    let labels: Vec<&str> = reading.prune_options.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(
        labels,
        ["Unused build cache", "Dangling images", "All unused images", "Stopped containers", "Unused anonymous volumes"]
    );
    let hints: Vec<&str> = reading.prune_options.iter().map(|o| o.hint.as_str()).collect();
    assert_eq!(hints[3], "2 of 3 stopped");
    assert_eq!(hints[4], "1 volume; named volumes are left out", "one anonymous volume reads in the singular");
    assert_eq!(hints[0], "2 unused entries; the next build is slower");
    assert_eq!(reading.prune_options[2].warning.as_deref(), Some("The next use pulls or builds the image again."));
    assert!(reading.pair_warning.starts_with("Stopped containers and anonymous volumes together"), "{}", reading.pair_warning);
    assert_eq!(reading.compact_blocked.as_deref(), Some("Stop Docker in step 2 before compacting."));
}

#[test]
fn ac_app_i18n_06_in_english_engine_notes_and_context_refusals_are_english() {
    let ctx = engine::parse_context(CONTEXT_LOCAL).unwrap();
    let windows = engine::EngineVersion { platform: Some("Docker Desktop 4.88.1 (237512)".into()), server_os: Some("windows".into()) };
    let refusal = i18n::with_language("en", || engine::context_refusal(&ctx, &windows)).unwrap();
    assert_eq!(refusal, "Docker Desktop is in Windows containers mode, which does not use docker_data.vhdx. Prune is blocked.");

    let missing = FakeRunner::new(|spec| match spec.program {
        Program::Docker => Err(RunError::CliMissing),
        _ => ok(""),
    });
    let mut no_docker = host(None);
    no_docker.disk = None;
    let reading = i18n::with_language("en", || service::read_status(&missing, &no_docker, &FakeFiles::default()));
    assert_eq!(
        reading.engine_note.as_deref(),
        Some("Docker Desktop is not installed on this PC: there is no Docker disk to clean.")
    );
    assert_eq!(reading.compact_blocked.as_deref(), Some("The Docker disk was not found."));

    let timed_out = version_fails_with(RunError::TimedOut { command: "docker version".into(), secs: 20 });
    let reading = i18n::with_language("en", || service::read_status(&timed_out, &host(Some("4.88.1")), &FakeFiles::with(Path::new(DISK), 10 * GB)));
    assert_eq!(
        reading.engine_note.as_deref(),
        Some("Docker Desktop is open, but the engine did not answer (no answer in 20 s). Read again shortly; if it persists, stop Docker in step 2.")
    );
    let timeout = i18n::with_language("en", || RunError::TimedOut { command: "docker desktop stop".into(), secs: 240 }.to_string());
    assert_eq!(timeout, "docker desktop stop took longer than 240 s and was stopped");
    assert_eq!(i18n::with_language("en", || RunError::CliMissing.to_string()), "the Docker CLI was not found");
}

#[test]
fn ac_app_i18n_06_in_english_compaction_errors_and_refusals_are_english() {
    let fx = Fixture::new("docker-i18n-en");
    let data_dir = fx.dir("data");
    let elevator = FakeElevator { data_dir: data_dir.clone(), response: ElevatedResponse::Refused, saw_journal: AtomicBool::new(false) };
    let files = FakeFiles::with(Path::new(DISK), 118 * GB);
    let reading = stopped_reading();
    let (unplugged, view) = i18n::with_language("en", || {
        (
            service::run_compaction(&reading, false, &data_dir, &elevator, &files).unwrap_err(),
            service::run_compaction(&reading, true, &data_dir, &elevator, &files).unwrap(),
        )
    });
    assert_eq!(unplugged, "Confirm the PC is plugged in before compacting.");
    assert_eq!(view.error.as_deref(), Some("Administrator permission refused"));

    let disk = PathBuf::from(DISK);
    let held = FakeFiles::with(&disk, 118 * GB);
    held.held_by_other.store(true, Ordering::SeqCst);
    let report = i18n::with_language("en", || vhdx::compact(&disk, Path::new(r"C:\data"), &FakeRunner::new(|_| ok("")), &held));
    assert_eq!(report.error.as_deref(), Some("The virtual disk is in use. Stop Docker and WSL in step 2 and try again."));

    let target = fx.file(r"WSL\DockerDesktopData\disk\docker_data.vhdx", 100);
    let other = fx.file(r"WSL\Other\disk\docker_data.vhdx", 100);
    let refused = i18n::with_language("en", || vhdx::validate_target(&other, Some(&target)).unwrap_err());
    assert!(refused.starts_with("request refused: ") && refused.contains("does not match the Docker disk"), "{refused}");
    assert_eq!(
        i18n::with_language("en", || service::run_prune(&FakeRunner::new(|_| ok("")), &[], None, &FakeFiles::default()).unwrap_err()),
        "No option checked."
    );
}

#[test]
fn ac_app_i18n_06_in_english_the_wsl_move_hint_keeps_the_command_and_reads_english() {
    let views = i18n::with_language("en", || wsl::list(&machine_distros(), &[], |_| None));
    let debian = views.iter().find(|d| d.name == "Debian").unwrap();
    assert_eq!(
        debian.move_hint.as_deref(),
        Some(r"wsl --shutdown, then wsl --manage Debian --move D:\WSL\Debian (WSL 2.5 or newer)")
    );
}
