//! Distros WSL do registro `Lxss` com o local de cada disco (AC-38, PROM-004). O app só mostra:
//! nada é movido; a distro no `C:` ganha o aviso e o comando de mudança para o `D:`.
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::registry::RegistryDistro;

/// Distro do Docker Desktop: o disco dela anda junto com o `docker_data.vhdx`.
pub const DOCKER_DISTRO: &str = "docker-desktop";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DistroView {
    pub name: String,
    pub vhd_path: String,
    pub size_bytes: Option<u64>,
    pub is_on_c: bool,
    pub is_running: bool,
    pub is_docker: bool,
    /// Como tirar do `C:` uma distro comum; a do Docker segue o guia do Docker.
    pub move_hint: Option<String>,
}

/// `\\?\C:\x` e `D:/x` viram `C:\x` e `D:\x`.
pub fn clean_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim().trim_start_matches(r"\\?\").replace('/', "\\");
    PathBuf::from(trimmed)
}

pub fn is_on_c(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    bytes.len() >= 2 && bytes[0].eq_ignore_ascii_case(&b'c') && bytes[1] == b':'
}

pub fn vhd_path(distro: &RegistryDistro) -> PathBuf {
    clean_path(&distro.base_path).join(distro.vhd_file_name.as_deref().filter(|n| !n.is_empty()).unwrap_or("ext4.vhdx"))
}

/// Pasta da distro `docker-desktop` (`…\DockerDesktopData\main`), se registrada.
pub fn docker_distro_base(distros: &[RegistryDistro]) -> Option<PathBuf> {
    distros.iter().find(|d| d.name.eq_ignore_ascii_case(DOCKER_DISTRO)).map(|d| clean_path(&d.base_path))
}

/// Linhas de `wsl --list --running --quiet` que são nomes registrados (a mensagem de "nenhuma em
/// execução" nunca casa com uma distro).
pub fn running_names(stdout: &str, distros: &[RegistryDistro]) -> Vec<String> {
    stdout
        .lines()
        .map(|line| line.trim().trim_matches('\u{0}'))
        .filter_map(|line| distros.iter().find(|d| d.name.eq_ignore_ascii_case(line)).map(|d| d.name.clone()))
        .collect()
}

pub fn list(distros: &[RegistryDistro], running: &[String], size_of: impl Fn(&Path) -> Option<u64>) -> Vec<DistroView> {
    let mut views: Vec<DistroView> = distros
        .iter()
        .map(|distro| {
            let path = vhd_path(distro);
            let on_c = is_on_c(&path);
            let is_docker = distro.name.eq_ignore_ascii_case(DOCKER_DISTRO);
            DistroView {
                name: distro.name.clone(),
                size_bytes: size_of(&path),
                vhd_path: path.display().to_string(),
                is_on_c: on_c,
                is_running: running.iter().any(|r| r.eq_ignore_ascii_case(&distro.name)),
                is_docker,
                move_hint: (on_c && !is_docker).then(|| {
                    format!("wsl --shutdown e depois wsl --manage {} --move D:\\WSL\\{} (WSL 2.5 ou mais novo)", distro.name, distro.name)
                }),
            }
        })
        .collect();
    // As do C: primeiro: são as que pedem atenção.
    views.sort_by_key(|v| (!v.is_on_c, v.name.to_ascii_lowercase()));
    views
}
