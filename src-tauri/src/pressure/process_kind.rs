//! Papel e rótulo de um processo: shell, CLI de agente, banco, interface do Play ou trabalho, e o
//! nome reconhecível do comando ("cargo build", "npm run dev", "playwright test").
use std::path::{Path, PathBuf};

use super::processes::ProcessInfo;

pub const SHELLS: &[&str] = &[
    "cmd.exe", "powershell.exe", "pwsh.exe", "bash.exe", "sh.exe", "zsh.exe", "conhost.exe", "openconsole.exe",
];
pub const AGENT_EXES: &[&str] = &["claude.exe", "codex.exe", "gemini.exe", "opencode.exe", "aider.exe"];
/// Marcas na linha de comando de uma CLI de agente rodando sobre o Node.
pub const AGENT_CMD_MARKS: &[&str] = &["live:start", "@anthropic-ai/claude-code", "@openai/codex", "@google/gemini-cli", "opencode-ai"];
pub const DATABASES: &[&str] = &[
    "postgres.exe", "mysqld.exe", "mariadbd.exe", "mongod.exe", "redis-server.exe", "memurai.exe", "sqlservr.exe",
];
pub const COMPILERS: &[&str] = &[
    "cargo.exe", "rustc.exe", "link.exe", "lld-link.exe", "ld.lld.exe", "cl.exe", "clang.exe", "clang++.exe", "gcc.exe",
    "g++.exe", "go.exe", "javac.exe", "msbuild.exe", "esbuild.exe",
];
/// Primeira palavra do rótulo de um test runner ou compilador sobre o Node ou o Python.
pub const RUNNER_LABELS: &[&str] = &["playwright", "vitest", "jest", "pytest", "mocha", "tsc", "nextest", "webpack", "vite build"];
pub const INTERPRETERS: &[&str] = &["node", "bun", "deno", "python", "python3", "py", "pythonw"];
pub const DEV_TOOLS: &[&str] = &[
    "node.exe", "bun.exe", "deno.exe", "npm.exe", "pnpm.exe", "yarn.exe", "cargo.exe", "rustc.exe", "python.exe",
    "python3.exe", "py.exe", "uv.exe", "java.exe", "go.exe", "dotnet.exe", "php.exe", "ruby.exe", "esbuild.exe",
];

pub fn stem(name: &str) -> &str {
    let file = name.rsplit(['\\', '/']).next().unwrap_or(name);
    file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file)
}

pub fn joined_cmd(p: &ProcessInfo) -> String {
    p.cmd.join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Shell,
    Agent,
    Database,
    PlayInternal,
    Other,
}

pub fn role_of(p: &ProcessInfo, play_dir: Option<&Path>) -> Role {
    let name = p.name.as_str();
    if SHELLS.contains(&name) {
        return Role::Shell;
    }
    if AGENT_EXES.contains(&name) {
        return Role::Agent;
    }
    let is_script_host = matches!(name, "node.exe" | "bun.exe");
    if is_script_host {
        let cmd = joined_cmd(p).replace('\\', "/");
        if AGENT_CMD_MARKS.iter().any(|mark| cmd.contains(mark)) {
            return Role::Agent;
        }
    }
    if DATABASES.contains(&name) {
        return Role::Database;
    }
    let exe_lower = p.exe.as_ref().map(|exe| exe.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let in_play_dir = play_dir
        .map(|dir| dir.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|dir| !dir.is_empty() && exe_lower.starts_with(&dir));
    if name == "msedgewebview2.exe" || exe_lower.contains("com.aioson.play") || in_play_dir {
        return Role::PlayInternal;
    }
    Role::Other
}

/// Nome de pacote a partir do caminho de um script dentro de `node_modules`.
pub fn package_of_script(script: &str) -> Option<String> {
    let normalized = script.replace('\\', "/");
    let after = normalized.rsplit_once("node_modules/")?.1;
    let mut parts = after.split('/');
    let first = parts.next()?;
    let package = if let Some(scope) = first.strip_prefix('@') {
        // `@playwright/test` → "playwright"; `@anthropic-ai/claude-code` → "claude-code".
        let name = parts.next().unwrap_or(scope);
        if name == "test" || name == "cli" { scope.to_string() } else { name.to_string() }
    } else {
        first.to_string()
    };
    Some(package)
}

pub fn script_label(script: &str) -> String {
    let base = stem(script);
    let base = base.trim_end_matches(".js").trim_end_matches(".cjs").trim_end_matches(".mjs").trim_end_matches(".py");
    match base {
        "npm-cli" => "npm".to_string(),
        "npx-cli" => "npx".to_string(),
        _ => match package_of_script(script) {
            Some(package) if package != "npm" => package,
            _ => base.to_string(),
        },
    }
}

pub fn is_word(arg: &str) -> bool {
    !arg.is_empty()
        && arg.len() <= 24
        && arg.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && arg.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Rótulo reconhecível do comando: "cargo build", "npm run dev", "playwright test", "vite".
pub fn command_label(p: &ProcessInfo) -> String {
    let first = p.cmd.first().map(String::as_str).unwrap_or(&p.name);
    let mut tool = stem(first).to_ascii_lowercase();
    let mut rest: &[String] = p.cmd.get(1..).unwrap_or(&[]);
    if INTERPRETERS.contains(&tool.as_str())
        && let Some(index) = rest.iter().position(|arg| !arg.starts_with('-'))
    {
        tool = script_label(&rest[index]);
        rest = &rest[index + 1..];
    }
    if matches!(tool.as_str(), "npx" | "pnpx" | "bunx")
        && let Some(index) = rest.iter().position(|arg| !arg.starts_with('-'))
    {
        tool = stem(&rest[index]).to_string();
        rest = &rest[index + 1..];
    }
    let words: Vec<&str> = rest.iter().take_while(|arg| is_word(arg)).take(2).map(String::as_str).collect();
    if words.is_empty() { tool } else { format!("{tool} {}", words.join(" ")) }
}

pub fn agent_tool(p: &ProcessInfo) -> String {
    if AGENT_EXES.contains(&p.name.as_str()) {
        return stem(&p.name).to_string();
    }
    let cmd = joined_cmd(p).replace('\\', "/");
    if let Some(tool) = p.cmd.iter().find_map(|arg| arg.strip_prefix("--tool=")) {
        return tool.to_string();
    }
    if cmd.contains("claude-code") {
        "claude".to_string()
    } else if cmd.contains("codex") {
        "codex".to_string()
    } else if cmd.contains("gemini") {
        "gemini".to_string()
    } else {
        "agente".to_string()
    }
}

/// Pasta da sessão: o projeto do `live:start <pasta>` ou a pasta do processo.
pub fn agent_dir(p: &ProcessInfo) -> Option<PathBuf> {
    let index = p.cmd.iter().position(|arg| arg == "live:start")?;
    p.cmd.get(index + 1).filter(|arg| !arg.starts_with('-')).map(PathBuf::from)
}

pub fn database_service(p: &ProcessInfo) -> Option<String> {
    let dir = p.exe.as_ref()?.parent()?;
    let dir = if dir.file_name().is_some_and(|name| name.eq_ignore_ascii_case("bin")) { dir.parent()? } else { dir };
    dir.file_name().map(|name| name.to_string_lossy().into_owned())
}
