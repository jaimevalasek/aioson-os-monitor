//! Operações com permissão de administrador (RULE-09): o processo principal roda sem elevação e,
//! quando um item precisa dela, roda o próprio binário com `--elevated <arquivo>` pelo UAC
//! (`ShellExecuteExW` com `runas`). O processo elevado aceita só operações fixas e revalida os
//! caminhos: nada fora das pastas fixas do Windows é tocado, e a compactação só aceita o
//! `docker_data.vhdx` que ele mesmo descobre de novo. O processo elevado recebe o idioma do app
//! com `--lang <etiqueta>`, então os erros que ele devolve saem no idioma em uso.
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::batch::actions;
use crate::docker::engine::{CommandRunner, SystemRunner};
use crate::docker::vhdx::{self, CompactionReport, DiscoveryInput, SystemFiles, VhdxFiles};
use crate::docker::{registry, wsl};
use crate::i18n;
use crate::scan::protect;

pub const ELEVATED_FLAG: &str = "--elevated";
/// Idioma do app que pediu a elevação: `--elevated <arquivo> --lang <etiqueta>`.
pub const LANGUAGE_FLAG: &str = "--lang";

/// Operações que o processo elevado aceita; qualquer outra é recusada antes de tocar o disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ElevatedOperation {
    /// Esvazia `C:\Windows\Temp` e `SoftwareDistribution\Download` (entradas da varredura).
    CleanWindowsTemp,
    /// Compacta o `docker_data.vhdx` (uma entrada: o caminho descoberto) e desanexa no fim.
    CompactVhdx,
}

impl ElevatedOperation {
    fn file_stem(self) -> &'static str {
        match self {
            ElevatedOperation::CleanWindowsTemp => "elevated-clean-windows-temp",
            ElevatedOperation::CompactVhdx => "elevated-compact-vhdx",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ElevatedRequest {
    pub operation: ElevatedOperation,
    pub entries: Vec<PathBuf>,
}

impl ElevatedRequest {
    pub fn clean_windows_temp(entries: Vec<PathBuf>) -> Self {
        Self { operation: ElevatedOperation::CleanWindowsTemp, entries }
    }

    pub fn compact_vhdx(path: PathBuf) -> Self {
        Self { operation: ElevatedOperation::CompactVhdx, entries: vec![path] }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryResult {
    pub path: PathBuf,
    pub error: Option<String>,
}

/// O que o processo elevado grava para o principal ler.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElevatedResult {
    pub error: Option<String>,
    pub entries: Vec<EntryResult>,
    /// Resultado de `compact-vhdx`.
    #[serde(default)]
    pub compaction: Option<CompactionReport>,
}

impl ElevatedResult {
    fn refused(error: String) -> Self {
        Self { error: Some(error), entries: Vec::new(), compaction: None }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ElevatedOutcome {
    /// O usuário respondeu "Não" no UAC.
    Refused,
    Failed(String),
    Done(Vec<EntryResult>),
}

/// Pede a elevação e executa (substituído nos testes).
pub trait ElevatedRunner {
    fn run(&self, request: &ElevatedRequest) -> ElevatedOutcome;
}

/// Resposta completa do processo elevado (a compactação precisa dos tamanhos medidos).
#[derive(Debug, Clone, PartialEq)]
pub enum ElevatedResponse {
    /// O usuário respondeu "Não" no UAC.
    Refused,
    /// O pedido não chegou a rodar ou não deixou resultado.
    Failed(String),
    Finished(ElevatedResult),
}

/// Pede a elevação e devolve o resultado inteiro (substituído nos testes).
pub trait ElevatedSender: Send + Sync {
    fn send(&self, request: &ElevatedRequest) -> ElevatedResponse;
}

/// Lê o pedido; operação desconhecida ou campo a mais é recusado.
pub fn parse_request(text: &str) -> Result<ElevatedRequest, String> {
    serde_json::from_str(text).map_err(|err| i18n::t_with("elevated.refused.unknown", &[("err", &err)]))
}

/// Pastas que `clean-windows-temp` pode esvaziar.
pub fn windows_temp_dirs(windows_dir: &Path) -> [PathBuf; 2] {
    [windows_dir.join("Temp"), windows_dir.join("SoftwareDistribution").join("Download")]
}

/// Só filhos diretos das pastas fixas, com caminho absoluto e sem `.`/`..`.
pub fn validate_entries(request: &ElevatedRequest, windows_dir: &Path) -> Result<(), String> {
    let allowed: Vec<String> = match request.operation {
        ElevatedOperation::CleanWindowsTemp => {
            windows_temp_dirs(windows_dir).iter().map(|d| protect::normalize(&d.to_string_lossy())).collect()
        }
        ElevatedOperation::CompactVhdx => return Err(i18n::t("elevated.refused.compact_no_entries")),
    };
    for entry in &request.entries {
        let is_plain = entry.is_absolute()
            && entry.components().all(|c| !matches!(c, Component::ParentDir | Component::CurDir))
            && entry.file_name().is_some();
        let parent = entry.parent().map(|p| protect::normalize(&p.to_string_lossy()));
        if !is_plain || !parent.is_some_and(|p| allowed.contains(&p)) {
            return Err(i18n::t_with("elevated.refused.outside", &[("path", &entry.display())]));
        }
    }
    Ok(())
}

/// Executa um pedido já validado: cada entrada sai sem seguir links.
pub fn execute(request: &ElevatedRequest, windows_dir: &Path) -> ElevatedResult {
    if let Err(error) = validate_entries(request, windows_dir) {
        return ElevatedResult::refused(error);
    }
    let entries = request
        .entries
        .iter()
        .map(|entry| {
            let mut removal = actions::Removal::default();
            actions::remove_entry(entry, &mut removal);
            EntryResult { path: entry.clone(), error: removal.failures.first().map(|(_, why)| why.clone()) }
        })
        .collect();
    ElevatedResult { error: None, entries, compaction: None }
}

/// `compact-vhdx`: uma entrada só, igual ao disco que o processo elevado descobre (`expected`).
pub fn execute_compaction(
    request: &ElevatedRequest,
    expected: Option<&Path>,
    work_dir: &Path,
    runner: &dyn CommandRunner,
    files: &dyn VhdxFiles,
) -> ElevatedResult {
    let target = match (request.operation, request.entries.as_slice()) {
        (ElevatedOperation::CompactVhdx, [path]) => path,
        _ => return ElevatedResult::refused(i18n::t("elevated.refused.compact_one_disk")),
    };
    if let Err(error) = vhdx::validate_target(target, expected) {
        return ElevatedResult::refused(error);
    }
    ElevatedResult { error: None, entries: Vec::new(), compaction: Some(vhdx::compact(target, work_dir, runner, files)) }
}

/// O disco do Docker como o processo elevado o vê: configurações do Docker, registro e local padrão.
fn docker_disk_from_env() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let (app_data, local_app_data) = (var("APPDATA")?, var("LOCALAPPDATA")?);
    let base = wsl::docker_distro_base(&registry::wsl_distros());
    let input = DiscoveryInput { app_data: &app_data, local_app_data: &local_app_data, docker_distro_base: base.as_deref() };
    vhdx::discover(&input).map(|location| location.path)
}

fn windows_dir_from_env() -> PathBuf {
    std::env::var_os("SystemRoot").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

fn result_path(request_path: &Path) -> PathBuf {
    request_path.with_extension("result.json")
}

pub fn request_path(data_dir: &Path, operation: ElevatedOperation) -> PathBuf {
    data_dir.join(format!("{}.json", operation.file_stem()))
}

/// Resultado que o processo elevado deixou (lido ao reabrir depois de uma queda).
pub fn read_left_result(data_dir: &Path, operation: ElevatedOperation) -> Option<ElevatedResult> {
    let text = fs::read_to_string(result_path(&request_path(data_dir, operation))).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn clear_left_files(data_dir: &Path, operation: ElevatedOperation) {
    let request = request_path(data_dir, operation);
    let _ = fs::remove_file(result_path(&request));
    let _ = fs::remove_file(request);
}

/// Entrada do processo elevado: `aioson-os-monitor.exe --elevated <arquivo> --lang <etiqueta>`.
/// Devolve o código de saída, ou `None` quando o processo não foi aberto para isso. Sem `--lang`
/// (ou com um idioma que não existe), vale a mesma regra da abertura do app (RULE-app-i18n-01).
pub fn run_if_requested(args: impl IntoIterator<Item = OsString>) -> Option<i32> {
    let mut args = args.into_iter().skip(1);
    if args.next()? != ELEVATED_FLAG {
        return None;
    }
    let request_path = PathBuf::from(args.next()?);
    let language = match (args.next(), args.next()) {
        (Some(flag), Some(tag)) if flag == LANGUAGE_FLAG => tag.into_string().ok(),
        _ => None,
    };
    let windows = i18n::windows_language::display_language();
    let tag = i18n::catalog().resolve(language.as_deref(), windows.as_deref());
    let result = i18n::with_language(&tag, || handle_request(&request_path));
    let code = if result.error.is_some() { 2 } else { 0 };
    let written = serde_json::to_string(&result).ok().and_then(|text| fs::write(result_path(&request_path), text).ok());
    Some(if written.is_some() { code } else { 3 })
}

fn handle_request(request_path: &Path) -> ElevatedResult {
    match fs::read_to_string(request_path).map_err(|err| err.to_string()).and_then(|text| parse_request(&text)) {
        Ok(request) => match request.operation {
            ElevatedOperation::CleanWindowsTemp => execute(&request, &windows_dir_from_env()),
            ElevatedOperation::CompactVhdx => {
                let work_dir = request_path.parent().map(Path::to_path_buf).unwrap_or_else(std::env::temp_dir);
                let runner = SystemRunner { docker: None };
                execute_compaction(&request, docker_disk_from_env().as_deref(), &work_dir, &runner, &SystemFiles)
            }
        },
        Err(error) => ElevatedResult::refused(error),
    }
}

/// Elevação de verdade, pelo UAC, com o pedido num arquivo da pasta de dados.
pub struct SystemElevation {
    pub data_dir: PathBuf,
}

impl ElevatedSender for SystemElevation {
    fn send(&self, request: &ElevatedRequest) -> ElevatedResponse {
        let request_path = request_path(&self.data_dir, request.operation);
        let response_path = result_path(&request_path);
        let _ = fs::remove_file(&response_path);
        let written = serde_json::to_string(request).map_err(|err| err.to_string()).and_then(|text| {
            fs::create_dir_all(&self.data_dir).and_then(|()| fs::write(&request_path, text)).map_err(|err| err.to_string())
        });
        if let Err(err) = written {
            return ElevatedResponse::Failed(i18n::t_with("elevated.error.prepare", &[("err", &err)]));
        }
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(err) => return ElevatedResponse::Failed(i18n::t_with("elevated.error.exe", &[("err", &err)])),
        };
        let args = format!("{ELEVATED_FLAG} \"{}\" {LANGUAGE_FLAG} \"{}\"", request_path.display(), i18n::active());
        let response = match sys::run_as_admin(&exe, &args) {
            sys::Launch::Refused => ElevatedResponse::Refused,
            sys::Launch::Failed(err) => ElevatedResponse::Failed(i18n::t_with("elevated.error.launch", &[("err", &err)])),
            sys::Launch::Exited => match fs::read_to_string(&response_path).ok().and_then(|t| serde_json::from_str::<ElevatedResult>(&t).ok()) {
                Some(result) => ElevatedResponse::Finished(result),
                None => ElevatedResponse::Failed(i18n::t("elevated.error.no_result")),
            },
        };
        let _ = fs::remove_file(&request_path);
        let _ = fs::remove_file(&response_path);
        response
    }
}

/// "Abrir Gerenciador de Tarefas" in the Health screen: the full process list lives in Windows' own tool.
pub fn open_task_manager() -> Result<(), String> {
    sys::shell_open("taskmgr.exe").map_err(|err| i18n::t_with("elevated.error.task_manager", &[("err", &err)]))
}

impl ElevatedRunner for SystemElevation {
    fn run(&self, request: &ElevatedRequest) -> ElevatedOutcome {
        match self.send(request) {
            ElevatedResponse::Refused => ElevatedOutcome::Refused,
            ElevatedResponse::Failed(reason) => ElevatedOutcome::Failed(reason),
            ElevatedResponse::Finished(ElevatedResult { error: Some(error), .. }) => ElevatedOutcome::Failed(error),
            ElevatedResponse::Finished(ElevatedResult { entries, .. }) => ElevatedOutcome::Done(entries),
        }
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
    const SEE_MASK_NOASYNC: u32 = 0x0000_0100;
    const SEE_MASK_FLAG_NO_UI: u32 = 0x0000_0400;
    const SW_HIDE: i32 = 0;
    const SW_SHOWNORMAL: i32 = 1;
    const INFINITE: u32 = 0xFFFF_FFFF;
    const ERROR_CANCELLED: i32 = 1223;

    /// SHELLEXECUTEINFOW.
    #[repr(C)]
    struct ShellExecuteInfo {
        cb_size: u32,
        f_mask: u32,
        hwnd: isize,
        lp_verb: *const u16,
        lp_file: *const u16,
        lp_parameters: *const u16,
        lp_directory: *const u16,
        n_show: i32,
        h_inst_app: isize,
        lp_id_list: *mut c_void,
        lp_class: *const u16,
        hkey_class: isize,
        dw_hot_key: u32,
        h_icon_or_monitor: isize,
        h_process: isize,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteExW(info: *mut ShellExecuteInfo) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn WaitForSingleObject(handle: isize, millis: u32) -> u32;
        fn CloseHandle(handle: isize) -> i32;
    }

    pub enum Launch {
        Refused,
        Failed(io::Error),
        Exited,
    }

    fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
        text.encode_wide().chain(Some(0)).collect()
    }

    /// Roda `exe` com `params` pedindo elevação (UAC) e espera terminar.
    pub fn run_as_admin(exe: &Path, params: &str) -> Launch {
        let verb = wide("runas".as_ref());
        let file = wide(exe.as_os_str());
        let parameters = wide(params.as_ref());
        let mut info = ShellExecuteInfo {
            cb_size: std::mem::size_of::<ShellExecuteInfo>() as u32,
            f_mask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            hwnd: 0,
            lp_verb: verb.as_ptr(),
            lp_file: file.as_ptr(),
            lp_parameters: parameters.as_ptr(),
            lp_directory: std::ptr::null(),
            n_show: SW_HIDE,
            h_inst_app: 0,
            lp_id_list: std::ptr::null_mut(),
            lp_class: std::ptr::null(),
            hkey_class: 0,
            dw_hot_key: 0,
            h_icon_or_monitor: 0,
            h_process: 0,
        };
        // SAFETY: a estrutura está preenchida com cbSize correto e as strings terminam em NUL e
        // vivem até o fim da chamada.
        let ok = unsafe { ShellExecuteExW(&mut info) };
        if ok == 0 {
            let err = io::Error::last_os_error();
            return if err.raw_os_error() == Some(ERROR_CANCELLED) { Launch::Refused } else { Launch::Failed(err) };
        }
        if info.h_process != 0 {
            // SAFETY: handle de processo devolvido por ShellExecuteExW com SEE_MASK_NOCLOSEPROCESS.
            unsafe {
                WaitForSingleObject(info.h_process, INFINITE);
                CloseHandle(info.h_process);
            }
        }
        Launch::Exited
    }

    /// Opens `file` the way Explorer does (verb `open`) without waiting. Programs whose manifest asks
    /// for elevation, like `taskmgr.exe`, fail through CreateProcess (error 740) but start here.
    /// A refused UAC prompt is not an error: the user chose not to open it.
    pub fn shell_open(file: &str) -> io::Result<()> {
        let verb = wide("open".as_ref());
        let file = wide(file.as_ref());
        let mut info = ShellExecuteInfo {
            cb_size: std::mem::size_of::<ShellExecuteInfo>() as u32,
            f_mask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            hwnd: 0,
            lp_verb: verb.as_ptr(),
            lp_file: file.as_ptr(),
            lp_parameters: std::ptr::null(),
            lp_directory: std::ptr::null(),
            n_show: SW_SHOWNORMAL,
            h_inst_app: 0,
            lp_id_list: std::ptr::null_mut(),
            lp_class: std::ptr::null(),
            hkey_class: 0,
            dw_hot_key: 0,
            h_icon_or_monitor: 0,
            h_process: 0,
        };
        // SAFETY: the struct has the right cbSize; the strings are NUL-terminated and outlive the call.
        let ok = unsafe { ShellExecuteExW(&mut info) };
        if ok == 0 {
            let err = io::Error::last_os_error();
            return if err.raw_os_error() == Some(ERROR_CANCELLED) { Ok(()) } else { Err(err) };
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod sys {
    use std::io;
    use std::path::Path;

    pub enum Launch {
        Refused,
        Failed(io::Error),
        Exited,
    }

    pub fn run_as_admin(_exe: &Path, _params: &str) -> Launch {
        Launch::Failed(io::Error::new(io::ErrorKind::Unsupported, "elevação só existe no Windows"))
    }

    pub fn shell_open(_file: &str) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "o Gerenciador de Tarefas só existe no Windows"))
    }
}
