//! "Aviso às sessões dos agentes" (AC-PG-26): instala e remove o hook de usuário do Aioson OS Monitor nos
//! arquivos das CLIs, com confirmação do dono na tela.
//!
//! - **Claude Code:** `~/.claude/settings.json` (ou `CLAUDE_CONFIG_DIR`), em `PostToolUse`,
//!   `PostToolUseFailure` e `UserPromptSubmit`. O Claude Code roda o hook no bash do Git, no Windows.
//! - **Codex:** `~/.codex/hooks.json` (ou `CODEX_HOME`), em `PostToolUse` (que também dispara com
//!   saída diferente de zero) e `UserPromptSubmit`, com `commandWindows` para o Windows. O Codex só
//!   roda um hook novo depois que o dono confia nele em `/hooks`.
//!
//! A mescla preserva todas as chaves e entradas que não são do Aioson OS Monitor (a ordem das listas também;
//! as chaves dos objetos saem em ordem alfabética), guarda uma cópia `.cleandev-bak` do arquivo antes
//! de mudar e grava por arquivo temporário e troca. Um arquivo
//! ilegível não muda nada e devolve o motivo. "Remover" tira só a entrada do Aioson OS Monitor.
//! `AIOSON_OS_MONITOR_AGENT_HOME` troca a pasta pessoal (só os testes definem).
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::i18n::{t, t_with};

/// Troca a pasta pessoal onde ficam `.claude` e `.codex` (testes de runtime).
pub const AGENT_HOME_ENV: &str = "AIOSON_OS_MONITOR_AGENT_HOME";
/// O que identifica a entrada do Aioson OS Monitor num arquivo de hooks.
pub const MARKER: &str = "--session-notice";
pub const BACKUP_SUFFIX: &str = ".cleandev-bak";
/// O hook sai na hora sem aviso; com aviso, lê a cadeia de processos (bem menos de 1 s).
const HOOK_TIMEOUT_SECS: u64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentCli {
    Claude,
    Codex,
}

impl AgentCli {
    pub const ALL: [AgentCli; 2] = [AgentCli::Claude, AgentCli::Codex];

    /// O nome que a árvore de processos dá à CLI ("claude", "codex").
    pub fn tool(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }

    fn events(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &["PostToolUse", "PostToolUseFailure", "UserPromptSubmit"],
            Self::Codex => &["PostToolUse", "UserPromptSubmit"],
        }
    }

    pub fn from_tool(tool: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|cli| cli.tool() == tool)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HookState {
    Installed,
    NotInstalled,
    /// Codex: instalado, mas o dono ainda precisa confiar no hook em `/hooks`.
    NeedsTrust,
    /// O arquivo existe e não dá para ler ou não é JSON: nada muda.
    Unreadable,
}

/// O estado do aviso numa CLI, como a seção de Configurações de pressão o mostra.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookStatus {
    pub cli: AgentCli,
    pub label: String,
    /// O arquivo que "Instalar" muda.
    pub file: String,
    pub backup: String,
    pub state: HookState,
    pub reason: Option<String>,
    pub events: Vec<String>,
}

fn home() -> PathBuf {
    if let Some(home) = std::env::var_os(AGENT_HOME_ENV).filter(|v| !v.is_empty()) {
        return PathBuf::from(home);
    }
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default()
}

fn env_dir(name: &str) -> Option<PathBuf> {
    // Com a pasta pessoal trocada pelos testes, as variáveis das CLIs não valem.
    if std::env::var_os(AGENT_HOME_ENV).is_some_and(|v| !v.is_empty()) {
        return None;
    }
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// O arquivo de hooks de cada CLI.
pub fn hooks_file(cli: AgentCli) -> PathBuf {
    match cli {
        AgentCli::Claude => env_dir("CLAUDE_CONFIG_DIR").unwrap_or_else(|| home().join(".claude")).join("settings.json"),
        AgentCli::Codex => codex_dir().join("hooks.json"),
    }
}

fn codex_dir() -> PathBuf {
    env_dir("CODEX_HOME").unwrap_or_else(|| home().join(".codex"))
}

fn backup_path(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(BACKUP_SUFFIX);
    PathBuf::from(name)
}

/// Aspas simples do bash: `'` vira `'\''`.
fn bash_quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\\', "/").replace('\'', r"'\''"))
}

/// O comando no bash (Claude Code; `command` do Codex): sem o exe, sai 0 sem texto.
pub fn bash_command(exe: &Path, data_dir: &Path) -> String {
    format!("{} {MARKER} --data-dir {} 2>/dev/null || true", bash_quote(exe), bash_quote(data_dir))
}

/// O comando no Windows (`commandWindows` do Codex): `if exist` deixa sair 0 sem o app.
pub fn windows_command(exe: &Path, data_dir: &Path) -> String {
    let exe = exe.to_string_lossy().replace('/', "\\");
    let dir = data_dir.to_string_lossy().replace('/', "\\");
    format!("cmd /d /c if exist \"{exe}\" \"{exe}\" {MARKER} --data-dir \"{dir}\"")
}

fn our_group(cli: AgentCli, exe: &Path, data_dir: &Path) -> Value {
    let mut hook = json!({ "type": "command", "command": bash_command(exe, data_dir), "timeout": HOOK_TIMEOUT_SECS });
    if cli == AgentCli::Codex {
        hook["commandWindows"] = Value::String(windows_command(exe, data_dir));
    }
    json!({ "hooks": [hook] })
}

fn is_ours(hook: &Value) -> bool {
    ["command", "commandWindows"].iter().any(|key| hook.get(key).and_then(Value::as_str).is_some_and(|c| c.contains(MARKER)))
}

/// Lê o arquivo: ausente é um objeto vazio; ilegível ou fora do formato é um erro com o motivo.
fn load(file: &Path) -> Result<Map<String, Value>, String> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(err) => return Err(t_with("pressure_be.hooks.read_failed", &[("err", &err)])),
    };
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(t("pressure_be.hooks.not_object")),
        Err(err) => Err(t_with("pressure_be.hooks.invalid_json", &[("err", &err)])),
    }
}

fn hooks_of(root: &mut Map<String, Value>) -> Result<&mut Map<String, Value>, String> {
    root.entry("hooks").or_insert_with(|| Value::Object(Map::new())).as_object_mut().ok_or_else(|| t("pressure_be.hooks.hooks_not_object"))
}

/// Tira as entradas do Aioson OS Monitor de um evento; um grupo que fica vazio sai. Devolve se tirou algo.
fn strip_ours(groups: &mut Vec<Value>) -> bool {
    let before = groups.len();
    let mut removed = false;
    for group in groups.iter_mut() {
        if let Some(hooks) = group.get_mut("hooks").and_then(Value::as_array_mut) {
            let count = hooks.len();
            hooks.retain(|hook| !is_ours(hook));
            removed |= hooks.len() != count;
        }
    }
    groups.retain(|group| group.get("hooks").and_then(Value::as_array).is_none_or(|hooks| !hooks.is_empty()));
    removed || groups.len() != before
}

/// Grava por arquivo temporário e troca, guardando antes a cópia do original.
fn write(file: &Path, root: &Map<String, Value>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(root).map_err(|err| err.to_string())? + "\n";
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|err| t_with("pressure_be.hooks.create_dir_failed", &[("err", &err)]))?;
    }
    if file.exists() {
        fs::copy(file, backup_path(file)).map_err(|err| t_with("pressure_be.hooks.backup_failed", &[("err", &err)]))?;
    }
    let mut temp = file.as_os_str().to_owned();
    temp.push(".cleandev-tmp");
    let temp = PathBuf::from(temp);
    fs::write(&temp, text).map_err(|err| t_with("pressure_be.hooks.write_failed", &[("err", &err)]))?;
    fs::rename(&temp, file).map_err(|err| {
        let _ = fs::remove_file(&temp);
        t_with("pressure_be.hooks.replace_failed", &[("err", &err)])
    })
}

/// Os índices dos grupos do Aioson OS Monitor em cada evento (para a confiança do Codex).
fn our_groups(root: &Map<String, Value>, cli: AgentCli) -> Vec<(&'static str, usize)> {
    let Some(hooks) = root.get("hooks").and_then(Value::as_object) else { return Vec::new() };
    cli.events()
        .iter()
        .filter_map(|event| {
            let groups = hooks.get(*event)?.as_array()?;
            let index = groups.iter().position(|g| g.get("hooks").and_then(Value::as_array).is_some_and(|h| h.iter().any(is_ours)))?;
            Some((*event, index))
        })
        .collect()
}

fn snake(event: &str) -> String {
    let mut out = String::new();
    for (i, ch) in event.chars().enumerate() {
        if ch.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(ch.to_ascii_lowercase());
    }
    out
}

/// O `config.toml` do Codex, onde ele guarda a confiança nos hooks.
pub fn codex_config_file() -> PathBuf {
    codex_dir().join("config.toml")
}

/// O Codex guarda a confiança em `config.toml` (`[hooks.state.'<arquivo>:<evento>:<grupo>:0']`).
fn codex_trusted(file: &Path, codex_config: &Path, groups: &[(&str, usize)]) -> bool {
    let Ok(config) = fs::read_to_string(codex_config) else { return false };
    let config = config.to_ascii_lowercase().replace('/', "\\");
    let file = file.to_string_lossy().to_ascii_lowercase().replace('/', "\\");
    groups.iter().all(|(event, index)| config.contains(&format!("{file}:{}:{index}:0", snake(event))))
}

/// O estado do aviso numa CLI agora.
pub fn status(cli: AgentCli) -> HookStatus {
    status_of(cli, &hooks_file(cli), &codex_config_file())
}

/// O estado do aviso no arquivo dado (`codex_config`: onde o Codex guarda a confiança).
pub fn status_of(cli: AgentCli, file: &Path, codex_config: &Path) -> HookStatus {
    let (state, reason) = match load(file) {
        Err(reason) => (HookState::Unreadable, Some(reason)),
        Ok(root) => {
            let groups = our_groups(&root, cli);
            if groups.is_empty() {
                (HookState::NotInstalled, None)
            } else if cli == AgentCli::Codex && !codex_trusted(file, codex_config, &groups) {
                (HookState::NeedsTrust, None)
            } else {
                (HookState::Installed, None)
            }
        }
    };
    HookStatus {
        cli,
        label: cli.label().to_string(),
        file: file.to_string_lossy().into_owned(),
        backup: backup_path(file).to_string_lossy().into_owned(),
        state,
        reason,
        events: cli.events().iter().map(|e| e.to_string()).collect(),
    }
}

/// A CLI tem o aviso instalado (no Codex, mesmo antes de confiar)?
pub fn is_installed(tool: &str) -> bool {
    AgentCli::from_tool(tool).is_some_and(|cli| matches!(status(cli).state, HookState::Installed | HookState::NeedsTrust))
}

/// "Instalar": põe (ou troca) a entrada do Aioson OS Monitor em cada evento, preservando o resto.
pub fn install(cli: AgentCli, exe: &Path, data_dir: &Path) -> Result<HookStatus, String> {
    install_into(cli, &hooks_file(cli), exe, data_dir)?;
    Ok(status(cli))
}

/// "{arquivo}: {motivo}. Nada mudou."
fn nothing_changed(file: &Path, reason: &str) -> String {
    t_with("pressure_be.hooks.nothing_changed", &[("file", &file.display()), ("reason", &reason)])
}

/// "Instalar" no arquivo dado.
pub fn install_into(cli: AgentCli, file: &Path, exe: &Path, data_dir: &Path) -> Result<(), String> {
    let mut root = load(file).map_err(|reason| nothing_changed(file, &reason))?;
    let hooks = hooks_of(&mut root).map_err(|reason| nothing_changed(file, &reason))?;
    for event in cli.events() {
        let groups = hooks.entry(event.to_string()).or_insert_with(|| Value::Array(Vec::new()));
        let groups = groups.as_array_mut().ok_or_else(|| {
            t_with("pressure_be.hooks.event_not_list", &[("file", &file.display()), ("event", event)])
        })?;
        strip_ours(groups);
        groups.push(our_group(cli, exe, data_dir));
    }
    write(file, &root).map_err(|reason| format!("{}: {reason}.", file.display()))
}

/// "Remover": tira só a entrada do Aioson OS Monitor; um evento que fica sem grupos sai.
pub fn remove(cli: AgentCli) -> Result<HookStatus, String> {
    remove_from(&hooks_file(cli))?;
    Ok(status(cli))
}

/// "Remover" no arquivo dado.
pub fn remove_from(file: &Path) -> Result<(), String> {
    if !file.exists() {
        return Ok(());
    }
    let mut root = load(file).map_err(|reason| nothing_changed(file, &reason))?;
    let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else { return Ok(()) };
    let mut changed = false;
    let events: Vec<String> = hooks.keys().cloned().collect();
    for event in events {
        let Some(groups) = hooks.get_mut(&event).and_then(Value::as_array_mut) else { continue };
        if strip_ours(groups) {
            changed = true;
            if groups.is_empty() {
                hooks.remove(&event);
            }
        }
    }
    if changed {
        write(file, &root).map_err(|reason| format!("{}: {reason}.", file.display()))?;
    }
    Ok(())
}
