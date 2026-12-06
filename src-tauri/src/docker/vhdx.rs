//! O `docker_data.vhdx`: descoberta pelo local configurado no Docker Desktop (AC-38) e a
//! compactação que o processo elevado executa (AC-41): montagem só leitura + `Optimize-VHD -Mode
//! Full`, ou `diskpart compact vdisk` sem Hyper-V, sempre desanexando no fim, mesmo com erro.
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::engine::{CommandRunner, CommandSpec, Program};
use crate::scan::protect;

pub const DATA_DISK: &str = "docker_data.vhdx";
/// Disco de dados das versões antigas (distro `docker-desktop-data`).
const LEGACY_DATA_DISK: &str = "ext4.vhdx";

/// De onde veio o caminho do disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VhdxSource {
    /// `CustomWslDistroDir` em `%APPDATA%\Docker\settings-store.json`.
    Settings,
    /// `BasePath` da distro `docker-desktop` no registro `Lxss`.
    Registry,
    /// Local padrão em `%LOCALAPPDATA%\Docker\wsl`.
    Default,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VhdxLocation {
    pub path: PathBuf,
    pub source: VhdxSource,
}

/// Pastas do usuário e o registro, já lidos (o teste passa uma fixture).
#[derive(Debug, Clone, Copy)]
pub struct DiscoveryInput<'a> {
    pub app_data: &'a Path,
    pub local_app_data: &'a Path,
    /// `BasePath` da distro `docker-desktop` (`…\DockerDesktopData\main`).
    pub docker_distro_base: Option<&'a Path>,
}

/// `CustomWslDistroDir` das configurações do Docker Desktop (o arquivo novo antes do antigo).
pub fn configured_dir(app_data: &Path) -> Option<PathBuf> {
    ["settings-store.json", "settings.json"].iter().find_map(|file| {
        let text = fs::read_to_string(app_data.join("Docker").join(file)).ok()?;
        let json: serde_json::Value = serde_json::from_str(&text).ok()?;
        let dir = json.get("CustomWslDistroDir").or_else(|| json.get("customWslDistroDir"))?.as_str()?;
        (!dir.trim().is_empty()).then(|| super::wsl::clean_path(dir))
    })
}

/// Primeiro arquivo que existe: local configurado, pasta da distro do Docker, local padrão.
pub fn discover(input: &DiscoveryInput<'_>) -> Option<VhdxLocation> {
    let mut candidates: Vec<(PathBuf, VhdxSource)> = Vec::new();
    if let Some(dir) = configured_dir(input.app_data) {
        candidates.push((dir.join("disk").join(DATA_DISK), VhdxSource::Settings));
    }
    if let Some(root) = input.docker_distro_base.and_then(Path::parent) {
        candidates.push((root.join("disk").join(DATA_DISK), VhdxSource::Registry));
    }
    let wsl = input.local_app_data.join("Docker").join("wsl");
    candidates.push((wsl.join("disk").join(DATA_DISK), VhdxSource::Default));
    candidates.push((wsl.join("data").join(LEGACY_DATA_DISK), VhdxSource::Default));
    candidates
        .into_iter()
        .find(|(path, _)| fs::metadata(path).is_ok_and(|m| m.is_file()))
        .map(|(path, source)| VhdxLocation { path, source })
}

/// O processo elevado só compacta o disco que ele mesmo descobre de novo: caminho absoluto, sem
/// `.`/`..`, nome de disco do Docker, arquivo comum (não link) e igual ao descoberto.
pub fn validate_target(requested: &Path, expected: Option<&Path>) -> Result<(), String> {
    let refuse = |why: &str| Err(format!("pedido recusado: {} {why}", requested.display()));
    let is_plain = requested.is_absolute() && requested.components().all(|c| !matches!(c, Component::ParentDir | Component::CurDir));
    if !is_plain {
        return refuse("não é um caminho absoluto simples");
    }
    let name = requested.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if name != DATA_DISK && name != LEGACY_DATA_DISK {
        return refuse("não é o disco de dados do Docker");
    }
    let Some(expected) = expected else { return refuse("não confere: o disco do Docker não foi encontrado") };
    if protect::normalize(&requested.to_string_lossy()) != protect::normalize(&expected.to_string_lossy()) {
        return refuse(&format!("não confere com o disco do Docker ({})", expected.display()));
    }
    let meta = fs::symlink_metadata(requested).map_err(|err| format!("pedido recusado: {} ({err})", requested.display()))?;
    if !meta.is_file() || is_reparse_point(&meta) {
        return refuse("não é um arquivo comum");
    }
    Ok(())
}

#[cfg(windows)]
fn is_reparse_point(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_reparse_point(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// Como a compactação foi feita.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompactionMethod {
    OptimizeVhd,
    Diskpart,
}

/// O que o processo elevado devolve: tamanhos medidos, método e se o disco ficou desanexado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactionReport {
    pub path: String,
    pub before_bytes: Option<u64>,
    pub after_bytes: Option<u64>,
    pub method: Option<CompactionMethod>,
    pub is_detached: bool,
    pub error: Option<String>,
}

/// O caminho do disco chega ao PowerShell só por esta variável; os scripts são constantes.
pub const VHDX_ENV: &str = "AIOSON_OS_MONITOR_VHDX";

/// Monta só leitura e sem letra, compacta em modo `Full` e desanexa mesmo se a compactação falhar.
/// Saída 10: a montagem falhou (sem Hyper-V, por exemplo), nada ficou anexado.
const OPTIMIZE_SCRIPT: &str = "$ErrorActionPreference = 'Stop'
$p = $env:AIOSON_OS_MONITOR_VHDX
try { Mount-VHD -Path $p -ReadOnly -NoDriveLetter } catch { [Console]::Error.WriteLine($_.Exception.Message); exit 10 }
$code = 0
try { Optimize-VHD -Path $p -Mode Full } catch { [Console]::Error.WriteLine($_.Exception.Message); $code = 11 }
try { Dismount-VHD -Path $p } catch { [Console]::Error.WriteLine($_.Exception.Message); if ($code -eq 0) { $code = 12 } }
exit $code";
pub const MOUNT_FAILED: i32 = 10;

const DISMOUNT_SCRIPT: &str = "$ErrorActionPreference = 'Stop'
Dismount-VHD -Path $env:AIOSON_OS_MONITOR_VHDX";

/// Compactar 120 GB leva tempo; o prazo só existe para não prender o processo para sempre.
const COMPACT_TIMEOUT: Duration = Duration::from_secs(4 * 60 * 60);
const DETACH_TIMEOUT: Duration = Duration::from_secs(5 * 60);

fn powershell(script: &str, path: &Path, timeout: Duration) -> CommandSpec {
    CommandSpec {
        program: Program::PowerShell,
        args: ["-NoProfile", "-NonInteractive", "-Command", script].iter().map(|s| s.to_string()).collect(),
        env: vec![(VHDX_ENV.to_string(), path.display().to_string())],
        timeout,
    }
}

pub fn optimize_spec(path: &Path) -> CommandSpec {
    powershell(OPTIMIZE_SCRIPT, path, COMPACT_TIMEOUT)
}

pub fn dismount_spec(path: &Path) -> CommandSpec {
    powershell(DISMOUNT_SCRIPT, path, DETACH_TIMEOUT)
}

pub fn diskpart_spec(script_file: &Path, timeout: Duration) -> CommandSpec {
    CommandSpec { program: Program::Diskpart, args: vec!["/s".to_string(), script_file.display().to_string()], env: Vec::new(), timeout }
}

/// O caminho vai entre aspas num script do `diskpart`: só ASCII visível, sem aspas.
fn diskpart_path(path: &Path) -> Result<String, String> {
    let text = path.display().to_string();
    let is_safe = path.is_absolute() && text.chars().all(|c| c.is_ascii() && !c.is_ascii_control() && c != '"');
    if is_safe { Ok(text) } else { Err(format!("o caminho {text} não pode ir para um script do diskpart")) }
}

pub fn diskpart_compact_script(path: &Path) -> Result<String, String> {
    let path = diskpart_path(path)?;
    Ok(format!("select vdisk file=\"{path}\"\r\nattach vdisk readonly\r\ncompact vdisk\r\ndetach vdisk\r\n"))
}

pub fn diskpart_detach_script(path: &Path) -> Result<String, String> {
    let path = diskpart_path(path)?;
    Ok(format!("select vdisk file=\"{path}\"\r\ndetach vdisk\r\n"))
}

/// Arquivos do disco (substituído nos testes).
pub trait VhdxFiles {
    fn size(&self, path: &Path) -> Option<u64>;
    /// Ninguém tem o arquivo aberto: abre em modo exclusivo e fecha.
    fn is_free(&self, path: &Path) -> bool;
    fn write_script(&self, path: &Path, text: &str) -> io::Result<()>;
    fn remove_script(&self, path: &Path);
}

pub struct SystemFiles;

impl VhdxFiles for SystemFiles {
    fn size(&self, path: &Path) -> Option<u64> {
        fs::metadata(path).ok().filter(|m| m.is_file()).map(|m| m.len())
    }

    fn is_free(&self, path: &Path) -> bool {
        is_free(path)
    }

    fn write_script(&self, path: &Path, text: &str) -> io::Result<()> {
        fs::write(path, text)
    }

    fn remove_script(&self, path: &Path) {
        let _ = fs::remove_file(path);
    }
}

/// O arquivo abre sem nenhum compartilhamento: nem o WSL nem uma montagem o seguram.
#[cfg(windows)]
pub fn is_free(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    OpenOptions::new().read(true).share_mode(0).open(path).is_ok()
}

#[cfg(not(windows))]
pub fn is_free(path: &Path) -> bool {
    OpenOptions::new().read(true).open(path).is_ok()
}

pub const IN_USE: &str = "O disco virtual está em uso. Pare o Docker e o WSL no passo 2 e tente de novo.";

fn run_diskpart(script: Result<String, String>, file: &Path, runner: &dyn CommandRunner, files: &dyn VhdxFiles, timeout: Duration) -> Result<(), String> {
    let script = script?;
    files.write_script(file, &script).map_err(|err| format!("não foi possível gravar o script do diskpart ({err})"))?;
    let result = runner.run(&diskpart_spec(file, timeout));
    files.remove_script(file);
    match result {
        Ok(out) if out.success() => Ok(()),
        Ok(out) => Err(format!("o diskpart terminou com erro ({})", out.error_summary())),
        Err(err) => Err(err),
    }
}

/// Sequência do processo elevado: mede, confere que o arquivo está livre, compacta pelo Hyper-V
/// (ou pelo `diskpart` quando a montagem falha) e sempre desanexa antes de medir de novo.
pub fn compact(path: &Path, work_dir: &Path, runner: &dyn CommandRunner, files: &dyn VhdxFiles) -> CompactionReport {
    let mut report = CompactionReport {
        path: path.display().to_string(),
        before_bytes: files.size(path),
        after_bytes: None,
        method: None,
        is_detached: false,
        error: None,
    };
    if report.before_bytes.is_none() {
        report.error = Some(format!("O disco virtual {} não foi encontrado.", path.display()));
        return report;
    }
    if !files.is_free(path) {
        report.error = Some(IN_USE.to_string());
        report.after_bytes = report.before_bytes;
        return report;
    }
    let compact_script = work_dir.join("aioson-os-monitor-diskpart-compact.txt");
    let detach_script = work_dir.join("aioson-os-monitor-diskpart-detach.txt");
    match runner.run(&optimize_spec(path)) {
        Ok(out) if out.success() => report.method = Some(CompactionMethod::OptimizeVhd),
        Ok(out) if out.code == Some(MOUNT_FAILED) => {
            report.method = Some(CompactionMethod::Diskpart);
            if let Err(err) = run_diskpart(diskpart_compact_script(path), &compact_script, runner, files, COMPACT_TIMEOUT) {
                report.error = Some(format!("A compactação pelo diskpart falhou: {err}. O Hyper-V também não montou o disco ({}).", out.error_summary()));
            }
        }
        Ok(out) => {
            report.method = Some(CompactionMethod::OptimizeVhd);
            report.error = Some(format!("O Optimize-VHD falhou ({}).", out.error_summary()));
        }
        Err(err) => report.error = Some(err),
    }
    // Sempre desanexar, mesmo depois de um erro (AC-41).
    if !files.is_free(path) {
        let _ = runner.run(&dismount_spec(path));
    }
    if !files.is_free(path) {
        let _ = run_diskpart(diskpart_detach_script(path), &detach_script, runner, files, DETACH_TIMEOUT);
    }
    report.is_detached = files.is_free(path);
    report.after_bytes = files.size(path);
    if !report.is_detached && report.error.is_none() {
        report.error = Some("O disco continuou anexado depois da compactação. Reinicie o Windows antes de abrir o Docker.".to_string());
    }
    report
}
