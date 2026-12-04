//! Leitura do registro do Windows (só leitura): distros WSL em `Lxss` e a instalação do Docker
//! Desktop. Chamadas diretas ao `advapi32`, no mesmo padrão do `elevated.rs`, sem crate extra.
use std::path::PathBuf;

/// Uma distro WSL como o registro `HKCU\…\Lxss\{guid}` a descreve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryDistro {
    pub name: String,
    pub base_path: String,
    /// `VhdFileName`; ausente nas distros antigas, que usam `ext4.vhdx`.
    pub vhd_file_name: Option<String>,
}

/// Instalação do Docker Desktop (chave de desinstalação, por usuário ou da máquina).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DesktopInstall {
    pub version: Option<String>,
    pub install_location: Option<PathBuf>,
}

const LXSS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";
const DOCKER_UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Docker Desktop";

/// Distros registradas para o usuário atual.
pub fn wsl_distros() -> Vec<RegistryDistro> {
    sys::subkeys(sys::Root::CurrentUser, LXSS_KEY)
        .into_iter()
        .filter_map(|guid| {
            let key = format!(r"{LXSS_KEY}\{guid}");
            let name = sys::string(sys::Root::CurrentUser, &key, "DistributionName")?;
            let base_path = sys::string(sys::Root::CurrentUser, &key, "BasePath")?;
            let vhd_file_name = sys::string(sys::Root::CurrentUser, &key, "VhdFileName");
            Some(RegistryDistro { name, base_path, vhd_file_name })
        })
        .collect()
}

/// Versão e pasta do Docker Desktop, mesmo com ele parado.
pub fn docker_desktop() -> DesktopInstall {
    [sys::Root::CurrentUser, sys::Root::LocalMachine]
        .into_iter()
        .map(|root| DesktopInstall {
            version: sys::string(root, DOCKER_UNINSTALL_KEY, "DisplayVersion"),
            install_location: sys::string(root, DOCKER_UNINSTALL_KEY, "InstallLocation").filter(|s| !s.is_empty()).map(PathBuf::from),
        })
        .find(|install| install.version.is_some() || install.install_location.is_some())
        .unwrap_or_default()
}

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;

    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as i32 as isize;
    const KEY_READ: u32 = 0x0002_0019;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;
    const ERROR_SUCCESS: i32 = 0;
    const MAX_KEY_NAME: usize = 256;

    #[derive(Clone, Copy)]
    pub enum Root {
        CurrentUser,
        LocalMachine,
    }

    impl Root {
        fn handle(self) -> isize {
            match self {
                Root::CurrentUser => HKEY_CURRENT_USER,
                Root::LocalMachine => HKEY_LOCAL_MACHINE,
            }
        }
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(key: isize, sub_key: *const u16, options: u32, sam: u32, result: *mut isize) -> i32;
        fn RegEnumKeyExW(
            key: isize,
            index: u32,
            name: *mut u16,
            name_len: *mut u32,
            reserved: *mut u32,
            class: *mut u16,
            class_len: *mut u32,
            last_write: *mut u64,
        ) -> i32;
        fn RegGetValueW(key: isize, sub_key: *const u16, value: *const u16, flags: u32, kind: *mut u32, data: *mut c_void, data_len: *mut u32) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn from_wide(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }

    /// Nomes das subchaves de `path`; vazio quando a chave não existe.
    pub fn subkeys(root: Root, path: &str) -> Vec<String> {
        let path = wide(path);
        let mut key: isize = 0;
        // SAFETY: `path` termina em NUL e vive até o fim da chamada; `key` recebe o handle.
        if unsafe { RegOpenKeyExW(root.handle(), path.as_ptr(), 0, KEY_READ, &mut key) } != ERROR_SUCCESS {
            return Vec::new();
        }
        let mut names = Vec::new();
        for index in 0.. {
            let mut buffer = [0u16; MAX_KEY_NAME];
            let mut len = MAX_KEY_NAME as u32;
            // SAFETY: `buffer` tem `len` posições; os ponteiros opcionais vão nulos.
            let status = unsafe {
                RegEnumKeyExW(
                    key,
                    index,
                    buffer.as_mut_ptr(),
                    &mut len,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            names.push(from_wide(&buffer[..len as usize]));
        }
        // SAFETY: handle aberto acima.
        unsafe { RegCloseKey(key) };
        names
    }

    /// Valor `REG_SZ` (ou `REG_EXPAND_SZ` já expandido) de `path\value`.
    pub fn string(root: Root, path: &str, value: &str) -> Option<String> {
        let path = wide(path);
        let value = wide(value);
        let mut size: u32 = 0;
        // SAFETY: primeira chamada só pergunta o tamanho (dados nulos).
        let status = unsafe {
            RegGetValueW(root.handle(), path.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut size)
        };
        if status != ERROR_SUCCESS || size == 0 {
            return None;
        }
        let mut buffer = vec![0u16; (size as usize).div_ceil(2) + 1];
        let mut len = (buffer.len() * 2) as u32;
        // SAFETY: `buffer` tem `len` bytes; o registro escreve no máximo isso.
        let status = unsafe {
            RegGetValueW(
                root.handle(),
                path.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut len,
            )
        };
        (status == ERROR_SUCCESS).then(|| from_wide(&buffer))
    }
}

#[cfg(not(windows))]
mod sys {
    #[derive(Clone, Copy)]
    pub enum Root {
        CurrentUser,
        LocalMachine,
    }

    pub fn subkeys(_root: Root, _path: &str) -> Vec<String> {
        Vec::new()
    }

    pub fn string(_root: Root, _path: &str, _value: &str) -> Option<String> {
        None
    }
}
