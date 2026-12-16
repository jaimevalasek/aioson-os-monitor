//! Chamada headless das CLIs (AC-16, RULE-07): o executável real (nunca o atalho `.cmd`, nunca uma
//! linha de shell), argumentos em vetor, pasta de trabalho temporária e vazia, sem ferramentas, hooks
//! nem MCP, sem gravar sessão e com o prazo da análise inteira. O prompt vai pela entrada padrão.
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::payload::RESPONSE_SCHEMA;
use super::selection::{Preference, Target};
use crate::settings::AiProvider;

/// Por que um provedor não entregou resposta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderFailure {
    NotInstalled,
    TimedOut,
    /// Outra análise começou e esta foi interrompida.
    Cancelled,
    /// Saiu com erro; o detalhe é a primeira linha do stderr.
    Failed(String),
}

/// Quem roda o provedor: a CLI real no app, um simulado nos testes.
pub trait AiRunner {
    /// Roda `provider` com `prompt` até `deadline` e devolve o stdout.
    fn run(&self, target: &Target, prompt: &str, deadline: Instant, cancel: &AtomicBool) -> Result<String, ProviderFailure>;
}

/// `claude -p --no-session-persistence --output-format json --json-schema <schema>`, sem nenhuma
/// ferramenta (`--tools ""`), só com MCP vindo de `--mcp-config` (nenhum), em modo seguro (sem
/// hooks, plugins, MCP nem CLAUDE.md) e com os hooks desligados também pelas configurações.
pub fn claude_args(schema: &str) -> Vec<String> {
    claude_selected_args(schema, &Preference::default())
}

fn claude_selected_args(schema: &str, choice: &Preference) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--no-session-persistence",
        "--output-format",
        "json",
        "--json-schema",
        schema,
        "--tools",
        "",
        "--strict-mcp-config",
        "--safe-mode",
        "--settings",
        r#"{"disableAllHooks":true}"#,
        "--disable-slash-commands",
    ]
    .iter()
    .map(|arg| arg.to_string())
    .collect();
    if let Some(model) = &choice.model {
        args.extend(["--model".into(), model.clone()]);
        if let Some(effort) = &choice.effort {
            args.extend(["--effort".into(), effort.clone()]);
        }
    } else {
        args.extend(["--effort".into(), "low".into()]);
    }
    args
}

/// Recursos do Codex desligados: ferramentas de shell, hooks, plugins, apps (MCP), navegador,
/// imagens, subagentes e espera. Sem nenhum deles o Codex só consegue responder.
pub const CODEX_DISABLED_FEATURES: &[&str] = &[
    "shell_tool",
    "unified_exec",
    "hooks",
    "plugins",
    "apps",
    "browser_use",
    "computer_use",
    "in_app_browser",
    "image_generation",
    "view_image",
    "multi_agent",
    "sleep_tool",
];

/// `codex exec --ephemeral --sandbox read-only --output-schema <arquivo>` na pasta vazia, sem a
/// configuração do usuário (servidores MCP) nem as regras dele, com as ferramentas desligadas.
pub fn codex_args(schema_path: &Path, workdir: &Path) -> Vec<String> {
    codex_selected_args(schema_path, workdir, &Preference::default())
}

fn codex_selected_args(schema_path: &Path, workdir: &Path, choice: &Preference) -> Vec<String> {
    let mut args: Vec<String> = [
        "exec",
        "--ephemeral",
        "--sandbox",
        "read-only",
        "--output-schema",
        &schema_path.display().to_string(),
        "--json",
        "--skip-git-repo-check",
        "--ignore-user-config",
        "--ignore-rules",
        "--color",
        "never",
        "-C",
        &workdir.display().to_string(),
        "-c",
        r#"web_search="disabled""#,
    ]
    .iter()
    .map(|arg| arg.to_string())
    .collect();
    for feature in CODEX_DISABLED_FEATURES {
        args.push("--disable".to_string());
        args.push((*feature).to_string());
    }
    if let Some(model) = &choice.model {
        args.extend(["--model".into(), model.clone()]);
        if let Some(level) = &choice.effort {
            args.extend(["-c".into(), format!(r#"model_reasoning_effort="{level}""#)]);
        }
    }
    // O prompt vem da entrada padrão.
    args.push("-".to_string());
    args
}

fn quote(arg: &str) -> String {
    if arg.is_empty() {
        "\"\"".to_string()
    } else if arg.contains([' ', '"', '{']) {
        format!("'{arg}'")
    } else {
        arg.to_string()
    }
}

/// A chamada como a tela de Configurações mostra ("chamada que o app faz").
pub fn display_call(provider: AiProvider) -> String {
    display_selected(provider, &Preference::default())
}

pub fn display_selected(provider: AiProvider, choice: &Preference) -> String {
    let (program, args) = match provider {
        AiProvider::Claude => ("claude", claude_selected_args("<schema>", choice)),
        AiProvider::Codex => ("codex", codex_selected_args(Path::new("schema.json"), Path::new(&crate::i18n::t("ai.call.empty_folder")), choice)),
        AiProvider::None => return crate::i18n::t("ai.call.none"),
    };
    let shown: Vec<String> = args.iter().map(|arg| if arg.starts_with('<') { arg.clone() } else { quote(arg) }).collect();
    format!("{program} {} < prompt", shown.join(" "))
}

/// Onde o instalador do npm guarda o executável real, a partir da pasta do atalho.
fn npm_layout(provider: AiProvider) -> &'static [&'static str] {
    match provider {
        AiProvider::Claude => &[r"node_modules\@anthropic-ai\claude-code\bin\claude.exe"],
        AiProvider::Codex => &[
            r"node_modules\@openai\codex\node_modules\@openai\codex-win32-x64\vendor\x86_64-pc-windows-msvc\bin\codex.exe",
            r"node_modules\@openai\codex-win32-x64\vendor\x86_64-pc-windows-msvc\bin\codex.exe",
        ],
        AiProvider::None => &[],
    }
}

/// Procura o executável nas pastas de `search_dirs` (o PATH): primeiro `<nome>.exe`, depois o
/// executável real atrás de um atalho `<nome>.cmd` do npm, depois a instalação nativa do Claude Code.
pub fn find_executable(provider: AiProvider, search_dirs: &[PathBuf], home: Option<&Path>) -> Option<PathBuf> {
    let name = match provider {
        AiProvider::Claude => "claude",
        AiProvider::Codex => "codex",
        AiProvider::None => return None,
    };
    if let Some(found) = search_dirs.iter().map(|dir| dir.join(format!("{name}.exe"))).find(|path| path.is_file()) {
        return Some(found);
    }
    let behind_shim = search_dirs
        .iter()
        .filter(|dir| dir.join(format!("{name}.cmd")).is_file())
        .flat_map(|dir| npm_layout(provider).iter().map(move |relative| dir.join(relative)))
        .find(|path| path.is_file());
    if behind_shim.is_some() {
        return behind_shim;
    }
    let native = home.map(|home| home.join(format!(r".local\bin\{name}.exe")));
    native.filter(|path| path.is_file())
}

pub fn resolve_executable(provider: AiProvider) -> Option<PathBuf> {
    let dirs: Vec<PathBuf> = env::var_os("PATH").map(|path| env::split_paths(&path).collect()).unwrap_or_default();
    let home = env::var_os("USERPROFILE").map(PathBuf::from);
    find_executable(provider, &dirs, home.as_deref())
}

/// Uma chamada pronta: programa, argumentos e a pasta de trabalho vazia.
#[derive(Debug, Clone)]
pub struct Invocation {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub workdir: PathBuf,
    /// Pasta temporária da chamada (contém `work\` e, no Codex, o schema); apagada no fim.
    pub scratch: PathBuf,
}

static NEXT_SCRATCH: AtomicU64 = AtomicU64::new(0);

pub(super) fn scratch_dir(base: &Path) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let seq = NEXT_SCRATCH.fetch_add(1, Ordering::SeqCst);
    base.join(format!("aioson-os-monitor-ai-{}-{nanos}-{seq}", std::process::id()))
}

/// Cria `<base>\aioson-os-monitor-ai-…\work` vazia; o schema do Codex fica ao lado, fora da pasta de trabalho.
pub fn prepare(provider: AiProvider, program: PathBuf, base: &Path) -> io::Result<Invocation> {
    prepare_with_schema(provider, program, base, RESPONSE_SCHEMA)
}

/// O mesmo preparo com outro schema de resposta (a IA conselheira de pressão usa o dela).
pub fn prepare_with_schema(provider: AiProvider, program: PathBuf, base: &Path, schema: &str) -> io::Result<Invocation> {
    prepare_selected(&Target { provider, preference: Preference::default(), blocked: None }, program, base, schema)
}

pub fn prepare_selected(target: &Target, program: PathBuf, base: &Path, schema: &str) -> io::Result<Invocation> {
    if target.blocked.is_some() || target.provider == AiProvider::None || !target.preference.valid(target.provider) {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    let scratch = scratch_dir(base);
    let workdir = scratch.join("work");
    fs::create_dir_all(&workdir)?;
    let args = match target.provider {
        AiProvider::Codex => {
            let schema_path = scratch.join("schema.json");
            fs::write(&schema_path, schema)?;
            codex_selected_args(&schema_path, &workdir, &target.preference)
        }
        _ => claude_selected_args(schema, &target.preference),
    };
    Ok(Invocation { program, args, workdir, scratch })
}

const POLL_EVERY: Duration = Duration::from_millis(100);

fn drain<R: Read + Send + 'static>(reader: Option<R>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut reader) = reader {
            let _ = reader.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Roda o processo na pasta de trabalho, escreve `stdin`, e espera até o prazo; no prazo ou no
/// cancelamento, encerra o processo.
pub fn run_process(invocation: &Invocation, stdin: &str, deadline: Instant, cancel: &AtomicBool) -> Result<String, ProviderFailure> {
    let mut command = Command::new(&invocation.program);
    command
        .args(&invocation.args)
        .current_dir(&invocation.workdir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: o app de bandeja não abre console para a CLI.
        command.creation_flags(0x0800_0000);
    }
    if cancel.load(Ordering::SeqCst) {
        return Err(ProviderFailure::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(ProviderFailure::TimedOut);
    }
    let mut child = command.spawn().map_err(|err| match err.kind() {
        io::ErrorKind::NotFound => ProviderFailure::NotInstalled,
        _ => ProviderFailure::Failed(err.to_string()),
    })?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    if let Some(mut input) = child.stdin.take() {
        let text = stdin.to_string();
        thread::spawn(move || {
            let _ = input.write_all(text.as_bytes());
        });
    }
    let status = loop {
        if cancel.load(Ordering::SeqCst) {
            stop(&mut child);
            return Err(ProviderFailure::Cancelled);
        }
        if Instant::now() >= deadline {
            stop(&mut child);
            return Err(ProviderFailure::TimedOut);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(POLL_EVERY),
            Err(err) => {
                stop(&mut child);
                return Err(ProviderFailure::Failed(err.to_string()));
            }
        }
    };
    let out = stdout.join().unwrap_or_default();
    let err = stderr.join().unwrap_or_default();
    if status.success() {
        return Ok(out);
    }
    // O Claude Code devolve o erro no JSON do stdout; o Codex, no stderr.
    if !out.trim().is_empty() {
        return Ok(out);
    }
    let detail = err.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    Err(ProviderFailure::Failed(detail.chars().take(160).collect()))
}

/// O provedor real: a CLI instalada, numa pasta temporária vazia que é apagada no fim.
pub struct CliRunner {
    pub temp_base: PathBuf,
    /// Schema da resposta: o da revisão de disco por padrão.
    pub schema: &'static str,
}

impl Default for CliRunner {
    fn default() -> Self {
        Self { temp_base: env::temp_dir(), schema: RESPONSE_SCHEMA }
    }
}

impl CliRunner {
    pub fn with_schema(schema: &'static str) -> Self {
        Self { schema, ..Self::default() }
    }
}

impl AiRunner for CliRunner {
    fn run(&self, target: &Target, prompt: &str, deadline: Instant, cancel: &AtomicBool) -> Result<String, ProviderFailure> {
        let provider = target.provider;
        let program = resolve_executable(provider).ok_or(ProviderFailure::NotInstalled)?;
        let invocation = prepare_selected(target, program, &self.temp_base, self.schema).map_err(|err| ProviderFailure::Failed(err.to_string()))?;
        let result = run_process(&invocation, prompt, deadline, cancel);
        let _ = fs::remove_dir_all(&invocation.scratch);
        result
    }
}
