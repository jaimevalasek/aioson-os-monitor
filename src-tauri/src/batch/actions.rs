//! Ações do lote: apagar sem seguir links (RULE-11) e rodar o comando oficial da ferramenta (RULE-10).
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::i18n;
use crate::scan::{catalog, catalog_extended};
use crate::scan::walker::{self, ATTR_DIRECTORY, ATTR_REPARSE_POINT};

const ERROR_ACCESS_DENIED: i32 = 5;
const ERROR_SHARING_VIOLATION: i32 = 32;
const ERROR_LOCK_VIOLATION: i32 = 33;
const ERROR_DIR_NOT_EMPTY: i32 = 145;
/// Tempo máximo de um comando de limpeza antes de ser encerrado.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// O que uma remoção conseguiu e o que falhou (AC-30).
#[derive(Debug, Default)]
pub struct Removal {
    pub removed: u64,
    pub failures: Vec<(PathBuf, String)>,
}

impl Removal {
    /// Motivo do item: a primeira falha e quantas mais houve.
    pub fn reason(&self) -> Option<String> {
        let (path, why) = self.failures.first()?;
        let more = self.failures.len() - 1;
        let suffix = if more == 0 { String::new() } else { i18n::t_with("batch_exec.error.and_more", &[("more", &more)]) };
        Some(format!("{why}: {}{suffix}", path.display()))
    }
}

fn failure_reason(err: &io::Error) -> String {
    match err.raw_os_error() {
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => i18n::t("batch_exec.error.file_in_use"),
        Some(ERROR_ACCESS_DENIED) => i18n::t("batch_exec.error.access_denied"),
        _ if err.kind() == io::ErrorKind::PermissionDenied => i18n::t("batch_exec.error.access_denied"),
        _ => i18n::t_with("batch_exec.error.delete_failed", &[("err", err)]),
    }
}

fn is_gone(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::NotFound
}

#[cfg(windows)]
fn attributes(meta: &fs::Metadata) -> u32 {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes()
}

#[cfg(not(windows))]
fn attributes(meta: &fs::Metadata) -> u32 {
    let mut attrs = 0;
    if meta.is_dir() {
        attrs |= ATTR_DIRECTORY;
    }
    if meta.file_type().is_symlink() {
        attrs |= ATTR_REPARSE_POINT;
    }
    attrs
}

/// Apaga um arquivo ou uma pasta inteira. Um link (simbólico ou junção) sai como link: o alvo
/// nunca é visitado nem tocado.
pub fn remove_entry(path: &Path, removal: &mut Removal) {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if is_gone(&err) => return,
        Err(err) => {
            removal.failures.push((path.to_path_buf(), failure_reason(&err)));
            return;
        }
    };
    let attrs = attributes(&meta);
    let is_dir = attrs & ATTR_DIRECTORY != 0;
    if attrs & ATTR_REPARSE_POINT != 0 {
        remove_link(path, is_dir, removal);
    } else if is_dir {
        remove_dir_tree(path, removal);
    } else {
        remove_file(path, removal);
    }
}

fn remove_link(path: &Path, is_dir: bool, removal: &mut Removal) {
    // RemoveDirectoryW/DeleteFileW num reparse point apagam o link, não o alvo.
    let result = if is_dir { fs::remove_dir(path) } else { fs::remove_file(path) };
    match result {
        Ok(()) => removal.removed += 1,
        Err(err) if is_gone(&err) => {}
        Err(err) => removal.failures.push((path.to_path_buf(), failure_reason(&err))),
    }
}

fn remove_dir_tree(dir: &Path, removal: &mut Removal) {
    match walker::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                let child = dir.join(&entry.name);
                if entry.is_link() {
                    remove_link(&child, entry.is_dir(), removal);
                } else if entry.is_dir() {
                    remove_dir_tree(&child, removal);
                } else {
                    remove_file(&child, removal);
                }
            }
        }
        Err(err) if is_gone(&err) => return,
        Err(err) => {
            removal.failures.push((dir.to_path_buf(), failure_reason(&err)));
            return;
        }
    }
    match fs::remove_dir(dir) {
        Ok(()) => removal.removed += 1,
        Err(err) if is_gone(&err) => {}
        // A pasta fica porque algo dentro dela falhou; o motivo já está registrado.
        Err(err) if err.raw_os_error() == Some(ERROR_DIR_NOT_EMPTY) && !removal.failures.is_empty() => {}
        Err(err) => removal.failures.push((dir.to_path_buf(), failure_reason(&err))),
    }
}

/// Tira o atributo somente leitura (comum em `.git` e pacotes) para poder apagar.
#[allow(clippy::permissions_set_readonly_false)]
fn clear_readonly(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else { return false };
    let mut permissions = meta.permissions();
    if !permissions.readonly() {
        return false;
    }
    permissions.set_readonly(false);
    fs::set_permissions(path, permissions).is_ok()
}

fn remove_file(path: &Path, removal: &mut Removal) {
    let result = match fs::remove_file(path) {
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied && clear_readonly(path) => fs::remove_file(path),
        other => other,
    };
    match result {
        Ok(()) => removal.removed += 1,
        Err(err) if is_gone(&err) => {}
        Err(err) => removal.failures.push((path.to_path_buf(), failure_reason(&err))),
    }
}

/// Apaga as entradas de um item; uma falha não impede as demais.
pub fn remove_entries(entries: &[PathBuf]) -> Removal {
    let mut removal = Removal::default();
    for entry in entries {
        remove_entry(entry, &mut removal);
    }
    removal
}

/// Comando externo em vetor de argumentos (nunca uma string de shell).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCommand {
    pub program: String,
    pub args: Vec<String>,
}

impl ToolCommand {
    /// Linha de comando como o modal a mostra (AC-23).
    pub fn display(&self) -> String {
        let quote = |arg: &String| if arg.contains(' ') { format!("\"{arg}\"") } else { arg.clone() };
        std::iter::once(self.program.clone()).chain(self.args.iter().map(quote)).collect::<Vec<_>>().join(" ")
    }
}

/// Comando oficial de uma regra (RULE-10): o store do pnpm sai por `pnpm store prune`, e o cache
/// de cada gerenciador de pacotes pelo comando fixo dele (`via` só escolhe entre os da tabela).
pub fn tool_command(rule: &str, path: &str, via: Option<&str>) -> Option<ToolCommand> {
    if rule == catalog::PNPM_STORE {
        return Some(ToolCommand {
            program: "pnpm".to_string(),
            args: ["store", "prune", "--store-dir", path].iter().map(|s| s.to_string()).collect(),
        });
    }
    if rule != catalog_extended::PACKAGE_MANAGER_CACHES {
        return None;
    }
    let pm = catalog_extended::package_manager_by_via(via?)?;
    Some(ToolCommand { program: pm.program.to_string(), args: pm.args.iter().map(|s| s.to_string()).collect() })
}

/// Executa os comandos das ferramentas (substituído nos testes).
pub trait ToolRunner {
    fn run(&self, command: &ToolCommand) -> Result<(), String>;
}

/// Executa no sistema: programa achado no PATH (`.exe` ou `.cmd`), sem console e com prazo.
pub struct SystemTools;

fn resolve_program(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .flat_map(|dir| ["exe", "cmd", "bat"].map(|ext| dir.join(format!("{name}.{ext}"))))
        .find(|candidate| candidate.is_file())
}

/// A ferramenta está no PATH (a varredura só oferece o comando de quem está instalado).
pub fn is_on_path(name: &str) -> bool {
    resolve_program(name).is_some()
}

/// Últimas linhas do erro do comando, para o motivo do item.
fn summarize(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(2)..].join(" · ");
    tail.chars().take(240).collect()
}

impl ToolRunner for SystemTools {
    fn run(&self, command: &ToolCommand) -> Result<(), String> {
        let program = resolve_program(&command.program)
            .ok_or_else(|| i18n::t_with("batch_exec.error.tool_not_found", &[("program", &command.program)]))?;
        let mut process = Command::new(program);
        process
            .args(&command.args)
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: o app de bandeja não abre console.
            process.creation_flags(0x0800_0000);
        }
        let mut child = process.spawn().map_err(|err| i18n::t_with("batch_exec.error.tool_spawn", &[("program", &command.program), ("err", &err)]))?;
        let mut stderr = child.stderr.take();
        let reader = thread::spawn(move || {
            let mut text = String::new();
            if let Some(pipe) = stderr.as_mut() {
                let _ = pipe.read_to_string(&mut text);
            }
            text
        });
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() > COMMAND_TIMEOUT => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(i18n::t_with("batch_exec.error.tool_timeout", &[("program", &command.program), ("minutes", &(COMMAND_TIMEOUT.as_secs() / 60))]));
                }
                Ok(None) => thread::sleep(Duration::from_millis(200)),
                Err(err) => return Err(i18n::t_with("batch_exec.error.tool_wait", &[("program", &command.program), ("err", &err)])),
            }
        };
        let errors = reader.join().unwrap_or_default();
        if status.success() {
            Ok(())
        } else {
            Err(i18n::t_with("batch_exec.error.tool_failed", &[("detail", &summarize(&errors))]))
        }
    }
}
