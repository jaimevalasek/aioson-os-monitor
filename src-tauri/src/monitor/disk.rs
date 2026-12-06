//! Leitura do espaço livre de um volume com `GetDiskFreeSpaceExW`.
use std::io;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskSpace {
    /// Bytes livres disponíveis para o usuário atual.
    pub free_bytes: u64,
    pub total_bytes: u64,
}

#[cfg(windows)]
pub fn read_space(root: &str) -> io::Result<DiskSpace> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            directory_name: *const u16,
            free_bytes_available_to_caller: *mut u64,
            total_number_of_bytes: *mut u64,
            total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }

    let wide: Vec<u16> = OsStr::new(root).encode_wide().chain(Some(0)).collect();
    let (mut free, mut total, mut total_free) = (0u64, 0u64, 0u64);
    // SAFETY: `wide` termina em NUL e os três ponteiros apontam para u64 válidos na pilha.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut total_free) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(DiskSpace {
        free_bytes: free,
        total_bytes: total,
    })
}

#[cfg(not(windows))]
pub fn read_space(_root: &str) -> io::Result<DiskSpace> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Aioson OS Monitor só lê discos no Windows",
    ))
}
