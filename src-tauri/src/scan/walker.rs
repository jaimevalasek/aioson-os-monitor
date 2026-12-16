//! Percurso de pastas sem seguir links (RULE-11) e medição com hard links contados uma vez.
//!
//! No Windows, cada pasta é lida com `GetFileInformationByHandleEx(FileIdBothDirectoryInfo)`:
//! uma chamada por pasta traz nome, atributos, tamanho, data e o id do arquivo de cada entrada,
//! sem abrir os arquivos. O id permite contar uma vez só um arquivo com vários hard links.
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

pub const ATTR_DIRECTORY: u32 = 0x10;
pub const ATTR_REPARSE_POINT: u32 = 0x400;

/// Uma entrada de pasta como o sistema de arquivos a descreve.
#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: OsString,
    pub attributes: u32,
    pub size: u64,
    /// Última modificação, em ms desde 1970.
    pub modified_ms: i64,
    /// Id do arquivo no volume (0 quando o sistema não informa).
    pub file_id: u64,
}

impl DirEntry {
    pub fn is_dir(&self) -> bool {
        self.attributes & ATTR_DIRECTORY != 0
    }

    /// Link simbólico, junção ou outro reparse point: nunca é percorrido nem medido.
    pub fn is_link(&self) -> bool {
        self.attributes & ATTR_REPARSE_POINT != 0
    }

    pub fn name_str(&self) -> Option<&str> {
        self.name.to_str()
    }

    pub fn name_is(&self, expected: &str) -> bool {
        self.name_str().is_some_and(|name| name.eq_ignore_ascii_case(expected))
    }
}

/// Lista as entradas de uma pasta (sem `.` e `..`), sem atravessar o link se `path` for um.
pub fn read_dir(path: &Path) -> io::Result<Vec<DirEntry>> {
    sys::read_dir(path)
}

/// Caminho em UTF-16 terminado em NUL, com o prefixo `\\?\` nos absolutos (chamadas diretas ao Windows).
#[cfg(windows)]
pub(crate) use sys::verbatim_wide;

/// Volume, file ID, last write time and length at scan time. Never sent to the WebView.
pub(crate) type EntryStamp = [u64; 5];

#[cfg(windows)]
pub(crate) use sys::entry_stamp;

#[cfg(not(windows))]
pub(crate) fn entry_stamp(_path: &Path) -> Option<EntryStamp> {
    None
}

/// O próprio caminho é um link (reparse point), sem segui-lo.
#[cfg(windows)]
pub fn is_link(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_attributes() & ATTR_REPARSE_POINT != 0)
}

#[cfg(not(windows))]
pub fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// Pasta real (não link) e existente.
pub fn is_real_dir(path: &Path) -> bool {
    path.is_dir() && !is_link(path)
}

/// Lembra os arquivos já contados, para que um arquivo com vários hard links entre uma vez só.
///
/// Os arquivos do store do pnpm ficam marcados: quando um `node_modules` aponta para eles,
/// eles deixam de contar como "sem uso" na estimativa do `pnpm store prune`.
#[derive(Default)]
pub struct LinkTracker {
    seen: HashSet<(u8, u64)>,
    store_files: HashMap<(u8, u64), u64>,
}

impl LinkTracker {
    /// Devolve `true` na primeira vez que o arquivo aparece.
    fn first_sighting(&mut self, volume: u8, file_id: u64, size: u64, is_store: bool) -> bool {
        if file_id == 0 {
            return true;
        }
        let key = (volume, file_id);
        if self.seen.insert(key) {
            if is_store {
                self.store_files.insert(key, size);
            }
            return true;
        }
        // Já visto: se era do store, agora sabemos que algum projeto o referencia.
        self.store_files.remove(&key);
        false
    }

    /// Bytes do store que nenhum `node_modules` varrido referencia.
    pub fn unreferenced_store_bytes(&self) -> u64 {
        self.store_files.values().sum()
    }
}

/// Resultado da medição de uma pasta.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Measure {
    pub bytes: u64,
    pub newest_ms: Option<i64>,
    /// Pastas que não puderam ser lidas (sem permissão, por exemplo).
    pub unread: u32,
    /// Primeiro caminho protegido encontrado dentro, com o motivo.
    pub protected_hit: Option<(PathBuf, &'static str)>,
}

impl Measure {
    pub fn add(&mut self, other: &Measure) {
        self.bytes += other.bytes;
        self.newest_ms = newest(self.newest_ms, other.newest_ms);
        self.unread += other.unread;
        if self.protected_hit.is_none() {
            self.protected_hit.clone_from(&other.protected_hit);
        }
    }
}

pub fn newest(a: Option<i64>, b: Option<i64>) -> Option<i64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, None) => x,
        (None, y) => y,
    }
}

/// Diz se uma entrada é protegida e por quê.
pub type ProtectionProbe<'a> = &'a dyn Fn(&Path, &DirEntry) -> Option<&'static str>;

/// Opções da medição.
#[derive(Default)]
pub struct MeasureOptions<'a> {
    /// `None` mede sem checar proteção.
    pub probe: Option<ProtectionProbe<'a>>,
    /// A pasta é o store do pnpm (ver [`LinkTracker`]).
    pub is_store: bool,
}

/// Volume do caminho pela letra do drive. Pontos de montagem são reparse points e nunca são
/// atravessados, então a letra identifica o volume de tudo o que é medido abaixo dela.
fn volume_of(path: &Path) -> u8 {
    path.as_os_str()
        .to_str()
        .and_then(|s| s.trim_start_matches(r"\\?\").bytes().next())
        .map(|b| b.to_ascii_uppercase())
        .unwrap_or(0)
}

/// Mede um arquivo ou uma pasta inteira sem entrar em links; `tick` é chamado a cada pasta lida.
pub fn measure(
    path: &Path,
    tracker: &mut LinkTracker,
    options: &MeasureOptions<'_>,
    tick: &mut dyn FnMut(&Path),
) -> Measure {
    let volume = volume_of(path);
    let mut result = Measure::default();
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        tick(&dir);
        let entries = match read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => {
                result.unread += 1;
                continue;
            }
        };
        for entry in entries {
            let child = dir.join(&entry.name);
            if result.protected_hit.is_none()
                && let Some(probe) = options.probe
                && let Some(reason) = probe(&child, &entry)
            {
                result.protected_hit = Some((child.clone(), reason));
            }
            if entry.is_link() {
                // RULE-11: o link conta como zero e o alvo nunca é visitado.
                continue;
            }
            if entry.is_dir() {
                stack.push(child);
                continue;
            }
            result.newest_ms = newest(result.newest_ms, Some(entry.modified_ms));
            if tracker.first_sighting(volume, entry.file_id, entry.size, options.is_store) {
                result.bytes += entry.size;
            }
        }
    }
    result
}

/// Mede uma entrada já listada (arquivo ou pasta) da pasta `parent`.
pub fn measure_entry(
    parent: &Path,
    entry: &DirEntry,
    tracker: &mut LinkTracker,
    options: &MeasureOptions<'_>,
    tick: &mut dyn FnMut(&Path),
) -> Measure {
    let path = parent.join(&entry.name);
    if entry.is_link() {
        return Measure::default();
    }
    if entry.is_dir() {
        return measure(&path, tracker, options, tick);
    }
    let mut result = Measure { newest_ms: Some(entry.modified_ms), ..Measure::default() };
    if let Some(probe) = options.probe {
        result.protected_hit = probe(&path, entry).map(|reason| (path.clone(), reason));
    }
    if tracker.first_sighting(volume_of(parent), entry.file_id, entry.size, options.is_store) {
        result.bytes = entry.size;
    }
    result
}

#[cfg(windows)]
mod sys {
    use super::DirEntry;
    use std::ffi::{OsString, c_void};
    use std::io;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;

    type Handle = isize;
    const INVALID_HANDLE_VALUE: Handle = -1;
    const FILE_LIST_DIRECTORY: u32 = 0x0001;
    const FILE_SHARE_ALL: u32 = 0x0000_0007;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_ID_BOTH_DIRECTORY_INFO: i32 = 10;
    const ERROR_NO_MORE_FILES: i32 = 18;
    /// 100 ns entre 1601-01-01 e 1970-01-01.
    const EPOCH_DIFF_MS: i64 = 11_644_473_600_000;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *const c_void,
            disposition: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn GetFileInformationByHandleEx(file: Handle, class: i32, buffer: *mut c_void, size: u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    struct HandleGuard(Handle);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            // SAFETY: o handle veio de CreateFileW válido e é fechado uma vez.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// Caminho absoluto com o prefixo `\\?\`, para passar do limite de 260 caracteres.
    pub(crate) fn verbatim_wide(path: &Path) -> Vec<u16> {
        let raw: Vec<u16> = path.as_os_str().encode_wide().map(|c| if c == u16::from(b'/') { u16::from(b'\\') } else { c }).collect();
        let backslash = u16::from(b'\\');
        let is_drive_absolute = raw.len() >= 3 && raw[1] == u16::from(b':') && raw[2] == backslash;
        let mut wide: Vec<u16> = if is_drive_absolute {
            r"\\?\".encode_utf16().chain(raw).collect()
        } else {
            raw
        };
        wide.push(0);
        wide
    }

    fn filetime_to_ms(filetime: i64) -> i64 {
        filetime / 10_000 - EPOCH_DIFF_MS
    }

    pub(crate) fn entry_stamp(path: &Path) -> Option<super::EntryStamp> {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use std::os::windows::io::AsRawHandle;
        const FILE_ID_INFO: i32 = 18;
        let file = std::fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path).ok()?;
        let meta = file.metadata().ok()?;
        if meta.file_attributes() & super::ATTR_REPARSE_POINT != 0 {
            return None;
        }
        let mut id = [0u64; 3];
        // SAFETY: the live handle and aligned buffer cover FILE_ID_INFO (volume + 128-bit ID).
        let ok = unsafe {
            GetFileInformationByHandleEx(file.as_raw_handle() as Handle, FILE_ID_INFO, id.as_mut_ptr().cast(), size_of_val(&id) as u32)
        };
        (ok != 0 && id[1..] != [0, 0]).then_some([id[0], id[1], id[2], meta.last_write_time(), meta.len()])
    }

    pub fn read_dir(path: &Path) -> io::Result<Vec<DirEntry>> {
        let wide = verbatim_wide(path);
        // SAFETY: `wide` termina em NUL; os demais argumentos são constantes válidas.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                FILE_LIST_DIRECTORY,
                FILE_SHARE_ALL,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                0,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let _guard = HandleGuard(handle);
        // Buffer alinhado em 8 bytes, como as entradas FILE_ID_BOTH_DIR_INFO exigem.
        let mut buffer = vec![0u64; 8 * 1024];
        let byte_len = (buffer.len() * 8) as u32;
        let mut entries = Vec::new();
        loop {
            // SAFETY: o buffer tem `byte_len` bytes graváveis e vive durante a chamada.
            let ok = unsafe {
                GetFileInformationByHandleEx(handle, FILE_ID_BOTH_DIRECTORY_INFO, buffer.as_mut_ptr().cast(), byte_len)
            };
            if ok == 0 {
                let err = io::Error::last_os_error();
                if err.raw_os_error() == Some(ERROR_NO_MORE_FILES) {
                    break;
                }
                return Err(err);
            }
            let base = buffer.as_ptr().cast::<u8>();
            let mut offset = 0usize;
            loop {
                // SAFETY: o sistema preencheu entradas encadeadas por NextEntryOffset dentro do buffer;
                // os campos são lidos nos offsets fixos de FILE_ID_BOTH_DIR_INFO, sem exigir alinhamento.
                let (next, entry) = unsafe {
                    let at = |field: usize| base.add(offset + field);
                    let next = at(0).cast::<u32>().read_unaligned() as usize;
                    let last_write = at(24).cast::<i64>().read_unaligned();
                    let end_of_file = at(40).cast::<i64>().read_unaligned();
                    let attributes = at(56).cast::<u32>().read_unaligned();
                    let name_bytes = at(60).cast::<u32>().read_unaligned() as usize;
                    let file_id = at(96).cast::<i64>().read_unaligned();
                    let name_ptr = at(104).cast::<u16>();
                    let name: Vec<u16> = (0..name_bytes / 2).map(|i| name_ptr.add(i).read_unaligned()).collect();
                    (
                        next,
                        DirEntry {
                            name: OsString::from_wide(&name),
                            attributes,
                            size: end_of_file.max(0) as u64,
                            modified_ms: filetime_to_ms(last_write),
                            file_id: file_id as u64,
                        },
                    )
                };
                if entry.name != "." && entry.name != ".." {
                    entries.push(entry);
                }
                if next == 0 {
                    break;
                }
                offset += next;
            }
        }
        Ok(entries)
    }
}

#[cfg(not(windows))]
mod sys {
    use super::DirEntry;
    use std::io;
    use std::path::Path;

    pub fn read_dir(_path: &Path) -> io::Result<Vec<DirEntry>> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "Aioson OS Monitor só varre pastas no Windows"))
    }
}
