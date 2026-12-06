//! Leitura da memória e da CPU da máquina: `GlobalMemoryStatusEx` (carga física e commit sobre o
//! limite) e `GetSystemTimes` (CPU total pela diferença entre duas leituras).
use std::io;

use serde::Serialize;

/// Uma leitura do sistema. A "memória" do PRD é o maior valor entre a carga física e o commit.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemSample {
    pub at_ms: u64,
    pub used_phys_bytes: u64,
    pub total_phys_bytes: u64,
    pub commit_used_bytes: u64,
    pub commit_limit_bytes: u64,
    /// CPU total da máquina, de 0 a 100. `None` só antes de existir uma leitura anterior.
    pub cpu_pct: Option<f64>,
}

impl SystemSample {
    pub fn physical_pct(&self) -> f64 {
        pct(self.used_phys_bytes, self.total_phys_bytes)
    }

    pub fn commit_pct(&self) -> f64 {
        pct(self.commit_used_bytes, self.commit_limit_bytes)
    }

    /// Definição do PRD: o maior entre a carga física e o commit em relação ao limite.
    pub fn memory_pct(&self) -> f64 {
        self.physical_pct().max(self.commit_pct())
    }
}

fn pct(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        (part as f64 / whole as f64 * 100.0).clamp(0.0, 100.0)
    }
}

/// Tempos acumulados de `GetSystemTimes`, em unidades de 100 ns. O tempo de kernel inclui o ocioso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

/// CPU ocupada entre duas leituras, de 0 a 100. Sem tempo decorrido, 0.
pub fn cpu_pct_between(prev: CpuTimes, cur: CpuTimes) -> f64 {
    let idle = cur.idle.saturating_sub(prev.idle);
    let total = cur.kernel.saturating_sub(prev.kernel) + cur.user.saturating_sub(prev.user);
    if total == 0 {
        return 0.0;
    }
    (total.saturating_sub(idle) as f64 / total as f64 * 100.0).clamp(0.0, 100.0)
}

/// Memória da máquina em bytes: física usada e total, commit usado e limite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryStatus {
    pub used_phys_bytes: u64,
    pub total_phys_bytes: u64,
    pub commit_used_bytes: u64,
    pub commit_limit_bytes: u64,
}

/// Lê memória e CPU; guarda os tempos da CPU para a próxima leitura.
pub struct Sampler {
    prev_cpu: Option<CpuTimes>,
}

impl Sampler {
    /// Já guarda os tempos da CPU: a primeira leitura, logo depois, tem a CPU.
    pub fn new() -> Self {
        Self {
            prev_cpu: read_cpu_times().ok(),
        }
    }

    pub fn read(&mut self, at_ms: u64) -> io::Result<SystemSample> {
        let memory = read_memory()?;
        let cpu_pct = match read_cpu_times() {
            Ok(cur) => {
                let pct = self.prev_cpu.map(|prev| cpu_pct_between(prev, cur));
                self.prev_cpu = Some(cur);
                pct
            }
            Err(err) => return Err(err),
        };
        Ok(SystemSample {
            at_ms,
            used_phys_bytes: memory.used_phys_bytes,
            total_phys_bytes: memory.total_phys_bytes,
            commit_used_bytes: memory.commit_used_bytes,
            commit_limit_bytes: memory.commit_limit_bytes,
            cpu_pct,
        })
    }
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
mod ffi {
    #[repr(C)]
    pub struct MemoryStatusEx {
        pub length: u32,
        pub memory_load: u32,
        pub total_phys: u64,
        pub avail_phys: u64,
        pub total_page_file: u64,
        pub avail_page_file: u64,
        pub total_virtual: u64,
        pub avail_virtual: u64,
        pub avail_extended_virtual: u64,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct FileTime {
        pub low: u32,
        pub high: u32,
    }

    impl FileTime {
        pub fn ticks(self) -> u64 {
            (u64::from(self.high) << 32) | u64::from(self.low)
        }
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
        pub fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    }
}

#[cfg(windows)]
pub fn read_memory() -> io::Result<MemoryStatus> {
    let mut status = ffi::MemoryStatusEx {
        length: std::mem::size_of::<ffi::MemoryStatusEx>() as u32,
        memory_load: 0,
        total_phys: 0,
        avail_phys: 0,
        total_page_file: 0,
        avail_page_file: 0,
        total_virtual: 0,
        avail_virtual: 0,
        avail_extended_virtual: 0,
    };
    // SAFETY: `status` é um MEMORYSTATUSEX válido na pilha com `dwLength` preenchido.
    if unsafe { ffi::GlobalMemoryStatusEx(&mut status) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(MemoryStatus {
        used_phys_bytes: status.total_phys.saturating_sub(status.avail_phys),
        total_phys_bytes: status.total_phys,
        // `ullTotalPageFile` é o limite de commit; `ullAvailPageFile`, o que ainda cabe nele.
        commit_used_bytes: status.total_page_file.saturating_sub(status.avail_page_file),
        commit_limit_bytes: status.total_page_file,
    })
}

#[cfg(windows)]
pub fn read_cpu_times() -> io::Result<CpuTimes> {
    let (mut idle, mut kernel, mut user) = (ffi::FileTime::default(), ffi::FileTime::default(), ffi::FileTime::default());
    // SAFETY: os três ponteiros apontam para FILETIME válidos na pilha.
    if unsafe { ffi::GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(CpuTimes {
        idle: idle.ticks(),
        kernel: kernel.ticks(),
        user: user.ticks(),
    })
}

#[cfg(not(windows))]
pub fn read_memory() -> io::Result<MemoryStatus> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "Aioson OS Monitor só lê a memória no Windows"))
}

#[cfg(not(windows))]
pub fn read_cpu_times() -> io::Result<CpuTimes> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "Aioson OS Monitor só lê a CPU no Windows"))
}
