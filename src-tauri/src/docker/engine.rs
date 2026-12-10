//! Docker Desktop pela CLI oficial (RULE-10): versão, contexto, uso (`docker system df`), containers
//! em execução, prunes na ordem da AC-39, `docker desktop stop|start` e `wsl --shutdown`. Todo
//! comando é um vetor de argumentos rodado por um `CommandRunner` (substituído nos testes).
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::i18n::{t, t_count, t_with};

/// Programas que o fluxo do Docker roda; os do Windows saem da pasta do sistema, nunca do PATH.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    Docker,
    Wsl,
    PowerShell,
    Diskpart,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: Program,
    pub args: Vec<String>,
    /// Variáveis extras: o caminho do disco chega ao PowerShell só por aqui, nunca no script.
    pub env: Vec<(String, String)>,
    pub timeout: Duration,
}

impl CommandSpec {
    fn new(program: Program, args: &[&str], timeout: Duration) -> Self {
        Self { program, args: args.iter().map(|a| a.to_string()).collect(), env: Vec::new(), timeout }
    }

    /// Linha de comando como a tela a mostra.
    pub fn display(&self) -> String {
        let name = match self.program {
            Program::Docker => "docker",
            Program::Wsl => "wsl",
            Program::PowerShell => "powershell",
            Program::Diskpart => "diskpart",
        };
        let quote = |arg: &String| if arg.contains(' ') { format!("\"{arg}\"") } else { arg.clone() };
        std::iter::once(name.to_string()).chain(self.args.iter().map(quote)).collect::<Vec<_>>().join(" ")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandOutput {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl CommandOutput {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }

    /// Últimas linhas do erro, para o motivo mostrado na tela.
    pub fn error_summary(&self) -> String {
        let text = if self.stderr.trim().is_empty() { &self.stdout } else { &self.stderr };
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let tail = lines[lines.len().saturating_sub(2)..].join(" · ");
        let tail: String = tail.chars().take(240).collect();
        if tail.is_empty() {
            t_with("docker_be.exit_code", &[("code", &self.code.map_or("?".to_string(), |c| c.to_string()))])
        } else {
            tail
        }
    }
}

/// Por que um comando não trouxe saída. Os erros que mudam o que a tela faz são variantes, não
/// texto: o texto segue o idioma (RULE-app-i18n-07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    CliMissing,
    /// Passou do prazo e foi encerrado.
    TimedOut { command: String, secs: u64 },
    /// Não deu para rodar ou acompanhar o comando.
    Failed(String),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CliMissing => f.write_str(&t(CLI_MISSING)),
            Self::TimedOut { command, secs } => {
                f.write_str(&t_with("docker_be.timed_out", &[("command", command), ("secs", secs)]))
            }
            Self::Failed(message) => f.write_str(message),
        }
    }
}

impl From<RunError> for String {
    fn from(err: RunError) -> Self {
        err.to_string()
    }
}

/// Roda um comando (substituído nos testes).
pub trait CommandRunner: Send + Sync {
    fn run(&self, spec: &CommandSpec) -> Result<CommandOutput, RunError>;
}

/// Saída de `wsl.exe` vem em UTF-16LE (sem `WSL_UTF8`); o resto em UTF-8.
pub fn decode_output(bytes: &[u8]) -> String {
    let looks_utf16 = bytes.len() >= 2 && bytes.len().is_multiple_of(2) && bytes.iter().skip(1).step_by(2).filter(|&&b| b == 0).count() * 2 >= bytes.len() / 2;
    if looks_utf16 {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        return String::from_utf16_lossy(&units).trim_start_matches('\u{feff}').to_string();
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn system_dir() -> PathBuf {
    let windows = std::env::var_os("SystemRoot").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    windows.join("System32")
}

/// `docker.exe`: no PATH ou na pasta do Docker Desktop (que pode estar fora do PATH).
pub fn find_docker(path_dirs: &[PathBuf], install_location: Option<&Path>) -> Option<PathBuf> {
    let in_path = path_dirs.iter().map(|dir| dir.join("docker.exe")).find(|p| p.is_file());
    in_path.or_else(|| install_location.map(|dir| dir.join(r"resources\bin\docker.exe")).filter(|p| p.is_file()))
}

/// Chave do catálogo: chame `t(CLI_MISSING)`.
pub const CLI_MISSING: &str = "docker_be.cli_missing";

/// Executa no sistema: sem console, com prazo, saída lida em paralelo.
pub struct SystemRunner {
    pub docker: Option<PathBuf>,
}

impl SystemRunner {
    fn program_path(&self, program: Program) -> Result<PathBuf, RunError> {
        match program {
            Program::Docker => self.docker.clone().ok_or(RunError::CliMissing),
            Program::Wsl => Ok(system_dir().join("wsl.exe")),
            Program::PowerShell => Ok(system_dir().join(r"WindowsPowerShell\v1.0\powershell.exe")),
            Program::Diskpart => Ok(system_dir().join("diskpart.exe")),
        }
    }
}

fn drain<R: Read + Send + 'static>(reader: Option<R>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut reader) = reader {
            let _ = reader.read_to_end(&mut bytes);
        }
        bytes
    })
}

impl CommandRunner for SystemRunner {
    fn run(&self, spec: &CommandSpec) -> Result<CommandOutput, RunError> {
        let program = self.program_path(spec.program)?;
        let mut command = Command::new(&program);
        command.args(&spec.args).current_dir(std::env::temp_dir()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        for (key, value) in &spec.env {
            command.env(key, value);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: o app de bandeja não abre console.
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn().map_err(|err| {
            RunError::Failed(t_with("docker_be.run_failed", &[("command", &spec.display()), ("err", &err)]))
        })?;
        let stdout = drain(child.stdout.take());
        let stderr = drain(child.stderr.take());
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() > spec.timeout => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(RunError::TimedOut { command: spec.display(), secs: spec.timeout.as_secs() });
                }
                Ok(None) => thread::sleep(Duration::from_millis(100)),
                Err(err) => {
                    return Err(RunError::Failed(t_with(
                        "docker_be.watch_failed",
                        &[("command", &spec.display()), ("err", &err)],
                    )))
                }
            }
        };
        Ok(CommandOutput {
            code: status.code(),
            stdout: decode_output(&stdout.join().unwrap_or_default()),
            stderr: decode_output(&stderr.join().unwrap_or_default()),
        })
    }
}

const QUICK: Duration = Duration::from_secs(20);
const DF_TIMEOUT: Duration = Duration::from_secs(90);
const PRUNE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const STOP_TIMEOUT: Duration = Duration::from_secs(240);
const START_TIMEOUT: Duration = Duration::from_secs(360);

/// O Docker Desktop no WSL usa o contexto `desktop-linux`.
pub const DESKTOP_CONTEXT: &str = "desktop-linux";
/// Versão a partir da qual mudar o local do disco não tem os bugs de cópia (AC-43).
pub const MOVE_MIN_VERSION: (u32, u32, u32) = (4, 98, 0);

fn docker(context: Option<&str>, args: &[&str], timeout: Duration) -> CommandSpec {
    let mut all: Vec<&str> = Vec::new();
    if let Some(context) = context {
        all.extend(["--context", context]);
    }
    all.extend(args);
    CommandSpec::new(Program::Docker, &all, timeout)
}

pub fn version_spec(context: Option<&str>) -> CommandSpec {
    docker(context, &["version", "--format", "{{json .}}"], QUICK)
}

pub fn context_inspect_spec() -> CommandSpec {
    docker(None, &["context", "inspect"], QUICK)
}

pub fn df_spec(context: &str) -> CommandSpec {
    docker(Some(context), &["system", "df", "--format", "{{json .}}"], DF_TIMEOUT)
}

pub fn df_verbose_spec(context: &str) -> CommandSpec {
    docker(Some(context), &["system", "df", "-v", "--format", "{{json .}}"], DF_TIMEOUT)
}

pub fn running_containers_spec(context: &str) -> CommandSpec {
    docker(Some(context), &["ps", "--format", "{{.Names}}"], QUICK)
}

pub fn desktop_status_spec() -> CommandSpec {
    docker(None, &["desktop", "status", "--format", "json"], QUICK)
}

pub fn desktop_stop_spec() -> CommandSpec {
    docker(None, &["desktop", "stop", "--timeout", "220"], STOP_TIMEOUT)
}

pub fn desktop_start_spec() -> CommandSpec {
    docker(None, &["desktop", "start", "--timeout", "340"], START_TIMEOUT)
}

/// Encerra todas as distros WSL, inclusive a do Docker (AC-40).
pub fn wsl_shutdown_spec() -> CommandSpec {
    CommandSpec::new(Program::Wsl, &["--shutdown"], Duration::from_secs(120))
}

pub fn wsl_running_spec() -> CommandSpec {
    let mut spec = CommandSpec::new(Program::Wsl, &["--list", "--running", "--quiet"], QUICK);
    spec.env.push(("WSL_UTF8".to_string(), "1".to_string()));
    spec
}

/// O que `docker version` diz do engine.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EngineVersion {
    /// `Server.Platform.Name`, como "Docker Desktop 4.88.1 (237512)"; `None` sem engine.
    pub platform: Option<String>,
    pub server_os: Option<String>,
}

impl EngineVersion {
    pub fn is_reachable(&self) -> bool {
        self.platform.is_some() || self.server_os.is_some()
    }

    /// "4.88.1" de "Docker Desktop 4.88.1 (237512)".
    pub fn desktop_version(&self) -> Option<String> {
        let rest = self.platform.as_deref()?.strip_prefix("Docker Desktop ")?;
        rest.split_whitespace().next().map(str::to_string)
    }
}

pub fn parse_version(stdout: &str) -> EngineVersion {
    let Ok(json) = serde_json::from_str::<Value>(stdout.trim()) else { return EngineVersion::default() };
    let server = json.get("Server").filter(|s| !s.is_null());
    EngineVersion {
        platform: server.and_then(|s| s.pointer("/Platform/Name")).and_then(Value::as_str).map(str::to_string),
        server_os: server.and_then(|s| s.get("Os")).and_then(Value::as_str).map(str::to_string),
    }
}

/// Contexto atual do Docker: nome e endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextInfo {
    pub name: String,
    pub endpoint: String,
}

pub fn parse_context(stdout: &str) -> Option<ContextInfo> {
    let json: Value = serde_json::from_str(stdout.trim()).ok()?;
    let first = json.as_array().and_then(|list| list.first()).unwrap_or(&json);
    Some(ContextInfo {
        name: first.get("Name")?.as_str()?.to_string(),
        endpoint: first.pointer("/Endpoints/docker/Host").and_then(Value::as_str).unwrap_or_default().to_string(),
    })
}

/// Só o engine local do Docker Desktop no WSL tem os dados dentro do `docker_data.vhdx` (BR-18):
/// endpoint em pipe nomeado deste PC, plataforma "Docker Desktop" e engine Linux.
pub fn context_refusal(context: &ContextInfo, version: &EngineVersion) -> Option<String> {
    let endpoint = context.endpoint.to_ascii_lowercase();
    if !endpoint.starts_with("npipe:////./pipe/") {
        let endpoint =
            if context.endpoint.is_empty() { t("docker_be.refusal.unknown_endpoint") } else { context.endpoint.clone() };
        return Some(t_with(
            "docker_be.refusal.remote_context",
            &[("name", &context.name), ("endpoint", &endpoint), ("context", &DESKTOP_CONTEXT)],
        ));
    }
    if !version.platform.as_deref().is_some_and(|p| p.starts_with("Docker Desktop")) {
        return Some(t_with("docker_be.refusal.not_desktop", &[("name", &context.name)]));
    }
    if version.server_os.as_deref().is_some_and(|os| os != "linux") {
        return Some(t("docker_be.refusal.windows_containers"));
    }
    None
}

/// "4.88.1" ≥ `min`? `None` quando a versão não é legível.
pub fn version_at_least(version: &str, min: (u32, u32, u32)) -> Option<bool> {
    let mut parts = version.trim().split(['.', '-', ' ']).map(|p| p.parse::<u32>());
    let major = parts.next()?.ok()?;
    let minor = parts.next().and_then(Result::ok).unwrap_or(0);
    let patch = parts.next().and_then(Result::ok).unwrap_or(0);
    Some((major, minor, patch) >= min)
}

/// Tamanho como o Docker escreve ("22.09GB", "36.9kB", "729.5MB (66%)", "N/A"): unidades decimais.
pub fn parse_size(text: &str) -> u64 {
    let text = text.trim();
    let number_end = text.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(text.len());
    let Ok(number) = text[..number_end].parse::<f64>() else { return 0 };
    let unit: String = text[number_end..].trim_start().chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let factor: f64 = match unit.as_str() {
        "" | "B" => 1.0,
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        "PB" => 1e15,
        "KiB" => 1024.0,
        "MiB" => 1024f64.powi(2),
        "GiB" => 1024f64.powi(3),
        "TiB" => 1024f64.powi(4),
        _ => return 0,
    };
    (number * factor).round() as u64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageLine {
    pub size_bytes: u64,
    pub reclaimable_bytes: u64,
    pub count: u32,
    pub active: u32,
}

/// Uso real dentro do disco virtual, pelas contas do próprio `docker system df`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerUsage {
    pub images: UsageLine,
    pub build_cache: UsageLine,
    pub containers: UsageLine,
    pub volumes: UsageLine,
}

impl DockerUsage {
    pub fn total_bytes(&self) -> u64 {
        self.images.size_bytes + self.build_cache.size_bytes + self.containers.size_bytes + self.volumes.size_bytes
    }
}

fn field<'a>(json: &'a Value, key: &str) -> &'a str {
    json.get(key).and_then(Value::as_str).unwrap_or_default()
}

pub fn parse_df(stdout: &str) -> Option<DockerUsage> {
    let mut usage = DockerUsage::default();
    let mut seen = false;
    for json in stdout.lines().filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok()) {
        let line = UsageLine {
            size_bytes: parse_size(field(&json, "Size")),
            reclaimable_bytes: parse_size(field(&json, "Reclaimable")),
            count: field(&json, "TotalCount").parse().unwrap_or(0),
            active: field(&json, "Active").parse().unwrap_or(0),
        };
        let slot = match field(&json, "Type") {
            "Images" => &mut usage.images,
            "Build Cache" => &mut usage.build_cache,
            "Containers" => &mut usage.containers,
            "Local Volumes" => &mut usage.volumes,
            _ => continue,
        };
        *slot = line;
        seen = true;
    }
    seen.then_some(usage)
}

/// O que cada opção do prune alcança, pelo `docker system df -v`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PruneBreakdown {
    pub dangling_images: (u32, u64),
    pub unused_images: u32,
    pub stopped_containers: u32,
    pub total_containers: u32,
    pub anonymous_volumes: (u32, u64),
    pub unused_build_cache: u32,
}

pub fn parse_df_verbose(stdout: &str) -> Option<PruneBreakdown> {
    let json: Value = serde_json::from_str(stdout.trim()).ok()?;
    let list = |key: &str| json.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut breakdown = PruneBreakdown::default();
    for image in list("Images") {
        if field(&image, "Containers") != "0" {
            continue;
        }
        breakdown.unused_images += 1;
        if field(&image, "Repository") == "<none>" && field(&image, "Tag") == "<none>" {
            let unique = field(&image, "UniqueSize");
            let size = if unique.is_empty() || unique == "N/A" { field(&image, "Size") } else { unique };
            breakdown.dangling_images.0 += 1;
            breakdown.dangling_images.1 += parse_size(size);
        }
    }
    let containers = list("Containers");
    breakdown.total_containers = containers.len() as u32;
    breakdown.stopped_containers = containers.iter().filter(|c| field(c, "State") != "running").count() as u32;
    for volume in list("Volumes") {
        if field(&volume, "Labels").contains("com.docker.volume.anonymous") && field(&volume, "Links") == "0" {
            breakdown.anonymous_volumes.0 += 1;
            breakdown.anonymous_volumes.1 += parse_size(field(&volume, "Size"));
        }
    }
    breakdown.unused_build_cache = list("BuildCache").iter().filter(|b| field(b, "InUse") != "true").count() as u32;
    Some(breakdown)
}

/// Opções do prune (AC-39). Volumes nomeados nunca aparecem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PruneOption {
    BuildCache,
    DanglingImages,
    UnusedImages,
    StoppedContainers,
    AnonymousVolumes,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PruneOptionView {
    pub id: PruneOption,
    pub label: String,
    pub hint: String,
    pub estimated_bytes: u64,
    /// Marcada quando o modal abre.
    pub is_default: bool,
    /// Aviso das opções que vêm desmarcadas.
    pub warning: Option<String>,
    /// Comando que esta opção roda.
    pub command: String,
}

/// Marcar containers e volumes juntos (AC-39). Chave do catálogo: chame `t(PAIR_WARNING)`.
pub const PAIR_WARNING: &str = "docker_be.prune.pair_warning";

pub fn prune_option_views(usage: &DockerUsage, breakdown: &PruneBreakdown, context: &str) -> Vec<PruneOptionView> {
    let command = |option| prune_commands(&[option], context).first().map(CommandSpec::display).unwrap_or_default();
    vec![
        PruneOptionView {
            id: PruneOption::BuildCache,
            label: t("docker_be.prune.build_cache.label"),
            hint: t_count("docker_be.prune.build_cache.hint", breakdown.unused_build_cache as u64, &[]),
            estimated_bytes: usage.build_cache.reclaimable_bytes,
            is_default: true,
            warning: None,
            command: command(PruneOption::BuildCache),
        },
        PruneOptionView {
            id: PruneOption::DanglingImages,
            label: t("docker_be.prune.dangling_images.label"),
            hint: t_count("docker_be.prune.dangling_images.hint", breakdown.dangling_images.0 as u64, &[]),
            estimated_bytes: breakdown.dangling_images.1,
            is_default: true,
            warning: None,
            command: command(PruneOption::DanglingImages),
        },
        PruneOptionView {
            id: PruneOption::UnusedImages,
            label: t("docker_be.prune.unused_images.label"),
            hint: t_count("docker_be.prune.unused_images.hint", breakdown.unused_images as u64, &[]),
            estimated_bytes: usage.images.reclaimable_bytes,
            is_default: false,
            warning: Some(t("docker_be.prune.unused_images.warning")),
            command: command(PruneOption::UnusedImages),
        },
        PruneOptionView {
            id: PruneOption::StoppedContainers,
            label: t("docker_be.prune.stopped_containers.label"),
            hint: t_with(
                "docker_be.prune.stopped_containers.hint",
                &[("stopped", &breakdown.stopped_containers), ("total", &breakdown.total_containers)],
            ),
            estimated_bytes: usage.containers.reclaimable_bytes,
            is_default: false,
            warning: Some(t("docker_be.prune.stopped_containers.warning")),
            command: command(PruneOption::StoppedContainers),
        },
        PruneOptionView {
            id: PruneOption::AnonymousVolumes,
            label: t("docker_be.prune.anonymous_volumes.label"),
            hint: t_count("docker_be.prune.anonymous_volumes.hint", breakdown.anonymous_volumes.0 as u64, &[]),
            estimated_bytes: breakdown.anonymous_volumes.1,
            is_default: false,
            warning: Some(t("docker_be.prune.anonymous_volumes.warning")),
            command: command(PruneOption::AnonymousVolumes),
        },
    ]
}

/// Comandos do prune na ordem da AC-39: volumes anônimos antes dos containers, depois imagens
/// (todas as sem uso já incluem as órfãs) e por fim o cache de build. Sempre no contexto conferido.
pub fn prune_commands(options: &[PruneOption], context: &str) -> Vec<CommandSpec> {
    let has = |option| options.contains(&option);
    let mut commands = Vec::new();
    if has(PruneOption::AnonymousVolumes) {
        commands.push(docker(Some(context), &["volume", "prune", "--force", "--filter", "label=com.docker.volume.anonymous"], PRUNE_TIMEOUT));
    }
    if has(PruneOption::StoppedContainers) {
        commands.push(docker(Some(context), &["container", "prune", "--force"], PRUNE_TIMEOUT));
    }
    if has(PruneOption::UnusedImages) {
        commands.push(docker(Some(context), &["image", "prune", "--all", "--force"], PRUNE_TIMEOUT));
    } else if has(PruneOption::DanglingImages) {
        commands.push(docker(Some(context), &["image", "prune", "--force"], PRUNE_TIMEOUT));
    }
    if has(PruneOption::BuildCache) {
        commands.push(docker(Some(context), &["builder", "prune", "--force"], PRUNE_TIMEOUT));
    }
    commands
}

/// Nomes, um por linha (`docker ps --format {{.Names}}`).
pub fn parse_names(stdout: &str) -> Vec<String> {
    stdout.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

/// O que o CLI responde quando o Docker Desktop nem está aberto (`docker desktop stop` fecha o app).
const DESKTOP_CLOSED: &str = "is docker desktop running";

/// Estado do Docker Desktop por `docker desktop status --format json` ("running", "stopped", …).
/// Com o app fechado não vem JSON: o CLI sai com erro e "Is Docker Desktop running?", e isso é parado.
pub fn parse_desktop_status(out: &CommandOutput) -> Option<String> {
    let json = serde_json::from_str::<Value>(out.stdout.trim()).ok();
    if let Some(status) = json.as_ref().and_then(|j| j.get("Status")).and_then(Value::as_str) {
        return Some(status.to_ascii_lowercase());
    }
    let text = format!("{}\n{}", out.stdout, out.stderr).to_ascii_lowercase();
    (!out.success() && text.contains(DESKTOP_CLOSED)).then(|| "stopped".to_string())
}
