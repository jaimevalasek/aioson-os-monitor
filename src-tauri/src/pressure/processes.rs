//! Instantâneo dos processos da máquina (pai, horário de criação, comando, pasta, memória, CPU e
//! E/S de disco, pelo `sysinfo`) e das portas TCP abertas para escuta (`GetExtendedTcpTable`).
use std::collections::HashMap;
use std::path::PathBuf;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// Um processo como as árvores o veem. `name` vem em minúsculas (`cargo.exe`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProcessInfo {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    /// Horário de criação em segundos desde 1970 (o `sysinfo` não dá mais precisão).
    pub started_at_s: u64,
    pub name: String,
    pub exe: Option<PathBuf>,
    pub cmd: Vec<String>,
    pub cwd: Option<PathBuf>,
    /// Working set, em bytes.
    pub memory_bytes: u64,
    /// CPU em relação à máquina inteira, de 0 a 100 (como no Gerenciador de Tarefas).
    pub cpu_pct: f64,
    /// Bytes lidos e gravados em disco desde a leitura anterior.
    pub disk_bytes: u64,
}

/// Processos e portas de uma leitura.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProcessTable {
    pub processes: Vec<ProcessInfo>,
    /// Portas TCP em escuta por PID.
    pub ports: HashMap<u32, Vec<u16>>,
}

/// Leitor reaproveitado entre leituras: o `sysinfo` guarda o histórico da CPU e lê comando, pasta
/// e executável uma vez por processo.
pub struct ProcessReader {
    system: System,
    logical_cpus: f64,
}

impl ProcessReader {
    pub fn new() -> Result<Self, String> {
        let system = System::new().map_err(|err| err.to_string())?;
        let logical_cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
        Ok(Self { system, logical_cpus })
    }

    pub fn read(&mut self) -> Result<ProcessTable, String> {
        let kind = ProcessRefreshKind::nothing()
            .with_memory()
            .with_cpu()
            .with_disk_usage()
            .with_cmd(UpdateKind::OnlyIfNotSet)
            .with_cwd(UpdateKind::OnlyIfNotSet)
            .with_exe(UpdateKind::OnlyIfNotSet)
            .without_tasks();
        self.system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        let processes: Vec<ProcessInfo> = self
            .system
            .processes()
            .values()
            .map(|process| {
                let disk = process.disk_usage();
                ProcessInfo {
                    pid: process.pid().as_u32(),
                    parent_pid: process.parent().map(|pid| pid.as_u32()),
                    started_at_s: process.start_time(),
                    name: process.name().to_string_lossy().to_ascii_lowercase(),
                    exe: process.exe().map(PathBuf::from),
                    cmd: process.cmd().iter().map(|arg| arg.to_string_lossy().into_owned()).collect(),
                    cwd: process.cwd().map(PathBuf::from),
                    memory_bytes: process.memory(),
                    cpu_pct: f64::from(process.cpu_usage()) / self.logical_cpus,
                    disk_bytes: disk.read_bytes.saturating_add(disk.written_bytes),
                }
            })
            .collect();
        if processes.is_empty() {
            return Err("o Windows não devolveu a lista de processos".to_string());
        }
        Ok(ProcessTable {
            processes,
            ports: listening_ports(),
        })
    }
}

#[cfg(windows)]
mod ffi {
    pub const AF_INET: u32 = 2;
    pub const AF_INET6: u32 = 23;
    /// `TCP_TABLE_OWNER_PID_LISTENER`.
    pub const OWNER_PID_LISTENER: u32 = 3;
    pub const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

    #[link(name = "iphlpapi")]
    unsafe extern "system" {
        pub fn GetExtendedTcpTable(
            table: *mut core::ffi::c_void,
            size: *mut u32,
            order: i32,
            af: u32,
            class: u32,
            reserved: u32,
        ) -> u32;
    }
}

/// Lê a tabela de escuta de uma família; cada linha é `row_words` palavras de 32 bits, com a porta
/// e o PID nas posições indicadas.
#[cfg(windows)]
fn read_listener_table(af: u32, row_words: usize, port_at: usize, pid_at: usize, out: &mut HashMap<u32, Vec<u16>>) {
    let mut size: u32 = 0;
    // SAFETY: com ponteiro nulo e tamanho 0, a função só informa o tamanho necessário.
    let first = unsafe { ffi::GetExtendedTcpTable(std::ptr::null_mut(), &mut size, 0, af, ffi::OWNER_PID_LISTENER, 0) };
    if first != ffi::ERROR_INSUFFICIENT_BUFFER || size == 0 {
        return;
    }
    // Folga para conexões abertas entre as duas chamadas.
    let mut buffer = vec![0u32; (size as usize).div_ceil(4) + 64];
    let mut capacity = (buffer.len() * 4) as u32;
    // SAFETY: `buffer` tem `capacity` bytes alinhados a 4, como a tabela exige.
    let result = unsafe {
        ffi::GetExtendedTcpTable(buffer.as_mut_ptr().cast(), &mut capacity, 0, af, ffi::OWNER_PID_LISTENER, 0)
    };
    if result != 0 {
        return;
    }
    let count = buffer[0] as usize;
    for row in 0..count {
        let base = 1 + row * row_words;
        if base + row_words > buffer.len() {
            break;
        }
        // A porta vem em ordem de rede nos 16 bits baixos.
        let port = u16::from_be((buffer[base + port_at] & 0xffff) as u16);
        let pid = buffer[base + pid_at];
        let ports = out.entry(pid).or_default();
        if !ports.contains(&port) {
            ports.push(port);
        }
    }
}

/// Portas TCP em escuta (IPv4 e IPv6) por PID.
#[cfg(windows)]
pub fn listening_ports() -> HashMap<u32, Vec<u16>> {
    let mut out = HashMap::new();
    // MIB_TCPROW_OWNER_PID: estado, endereço local, porta local, endereço remoto, porta remota, PID.
    read_listener_table(ffi::AF_INET, 6, 2, 5, &mut out);
    // MIB_TCP6ROW_OWNER_PID: endereço local (4), escopo, porta local, endereço remoto (4), escopo,
    // porta remota, estado, PID.
    read_listener_table(ffi::AF_INET6, 14, 5, 13, &mut out);
    for ports in out.values_mut() {
        ports.sort_unstable();
    }
    out
}

#[cfg(not(windows))]
pub fn listening_ports() -> HashMap<u32, Vec<u16>> {
    HashMap::new()
}
