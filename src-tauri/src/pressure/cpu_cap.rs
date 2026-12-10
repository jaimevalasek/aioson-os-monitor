//! Teto de CPU por job object com nome (AC-PG-25, RULE-07): `Local\CleanDev-cpucap-{pid}-{criação}`
//! com `JOBOBJECT_CPU_RATE_CONTROL_INFORMATION` (ENABLE | HARD_CAP). Os filhos novos da árvore
//! nascem dentro do job.
//!
//! Spike de 2026-12-04 (`researchs/resource-pressure-spike-2026/summary.md`): o nome do job some
//! quando o último handle fecha, mesmo com o processo dentro. Por isso, ao criar o teto, o app
//! duplica o handle do job para dentro do próprio processo limitado (`DuplicateHandle`): o nome vive
//! enquanto o alvo vive, e a recuperação depois de uma queda reabre o job pelo nome do diário.
//! Tirar o teto é zerar o controle de CPU: o Windows não tira processos de um job.
use super::control::{ControlError, ControlErrorKind, ProcessKey};

/// Nome do job do teto de uma árvore, pela raiz.
pub fn job_name(root: ProcessKey) -> String {
    format!("Local\\CleanDev-cpucap-{}-{}", root.pid, root.started_at_s)
}

#[cfg(windows)]
mod ffi {
    use super::{ControlError, ControlErrorKind, ProcessKey};
    use crate::i18n::{t, t_with};
    use crate::pressure::control::open_checked;

    const PROCESS_TERMINATE: u32 = 0x0001;
    const PROCESS_DUP_HANDLE: u32 = 0x0040;
    const PROCESS_SET_QUOTA: u32 = 0x0100;
    /// `JOB_OBJECT_ALL_ACCESS`: só `SET_ATTRIBUTES` não basta para mexer no controle de CPU (o spike
    /// reabriu o job assim).
    const JOB_OBJECT_ALL_ACCESS: u32 = 0x001F_001F;
    /// `JobObjectCpuRateControlInformation` em `JOBOBJECTINFOCLASS`.
    const CPU_RATE_CONTROL_CLASS: i32 = 15;
    const CPU_RATE_CONTROL_ENABLE: u32 = 0x1;
    const CPU_RATE_CONTROL_HARD_CAP: u32 = 0x4;
    const DUPLICATE_SAME_ACCESS: u32 = 0x2;
    /// ERROR_FILE_NOT_FOUND: o job não existe mais (o processo limitado terminou).
    const NOT_FOUND: u32 = 2;

    #[repr(C)]
    struct CpuRateControl {
        control_flags: u32,
        /// Em centésimos de ponto percentual da máquina: 5000 = 50%.
        cpu_rate: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *const core::ffi::c_void, name: *const u16) -> isize;
        fn OpenJobObjectW(access: u32, inherit: i32, name: *const u16) -> isize;
        fn SetInformationJobObject(job: isize, class: i32, info: *const CpuRateControl, size: u32) -> i32;
        fn QueryInformationJobObject(job: isize, class: i32, info: *mut CpuRateControl, size: u32, returned: *mut u32) -> i32;
        fn AssignProcessToJobObject(job: isize, process: isize) -> i32;
        fn DuplicateHandle(source_process: isize, source: isize, target_process: isize, target: *mut isize, access: u32, inherit: i32, options: u32) -> i32;
        fn GetCurrentProcess() -> isize;
        fn CloseHandle(handle: isize) -> i32;
        fn GetLastError() -> u32;
    }

    struct Job(isize);

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: o handle veio de `CreateJobObjectW`/`OpenJobObjectW` e é fechado uma vez só.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn last_error() -> u32 {
        // SAFETY: sem argumentos; lê o erro da thread atual.
        unsafe { GetLastError() }
    }

    /// `action` é a chave do catálogo da ação ("pressure_be.action.*").
    fn failed(action: &str) -> ControlError {
        let action = t(action);
        match last_error() {
            5 => ControlError::new(
                ControlErrorKind::Denied,
                t_with("pressure_be.control.denied", &[("action", &action)]),
            ),
            code => ControlError::new(ControlErrorKind::Failed, t_with("pressure_be.control.failed", &[("action", &action), ("code", &code)])),
        }
    }

    fn set_rate(job: &Job, rate_pct: Option<u32>) -> Result<(), ControlError> {
        let info = match rate_pct {
            Some(pct) => CpuRateControl { control_flags: CPU_RATE_CONTROL_ENABLE | CPU_RATE_CONTROL_HARD_CAP, cpu_rate: pct * 100 },
            None => CpuRateControl { control_flags: 0, cpu_rate: 0 },
        };
        let size = std::mem::size_of::<CpuRateControl>() as u32;
        // SAFETY: o job é válido e `info` vive na pilha durante a chamada.
        if unsafe { SetInformationJobObject(job.0, CPU_RATE_CONTROL_CLASS, &info, size) } == 0 {
            return Err(failed("pressure_be.action.cap_cpu"));
        }
        Ok(())
    }

    /// Cria (ou reabre) o job da raiz, liga o teto e põe a raiz e os outros processos dentro. A raiz
    /// é obrigatória; um filho que terminou ou recusou fica de fora, e os filhos novos nascem dentro.
    pub fn cap(root: ProcessKey, members: &[ProcessKey], rate_pct: u32) -> Result<String, ControlError> {
        let name = super::job_name(root);
        let wide_name = wide(&name);
        // SAFETY: atributos nulos (padrão) e nome terminado em zero.
        let raw = unsafe { CreateJobObjectW(std::ptr::null(), wide_name.as_ptr()) };
        if raw == 0 {
            return Err(failed("pressure_be.action.create_cap"));
        }
        let job = Job(raw);
        set_rate(&job, Some(rate_pct))?;
        let root_handle = open_checked(root, PROCESS_SET_QUOTA | PROCESS_TERMINATE | PROCESS_DUP_HANDLE, "pressure_be.action.cap_cpu")?;
        // SAFETY: os dois handles são válidos e têm os acessos pedidos.
        if unsafe { AssignProcessToJobObject(job.0, root_handle.0) } == 0 {
            let err = failed("pressure_be.action.cap_cpu");
            let _ = set_rate(&job, None);
            return Err(err);
        }
        for key in members.iter().filter(|key| **key != root) {
            if let Ok(handle) = open_checked(*key, PROCESS_SET_QUOTA | PROCESS_TERMINATE, "pressure_be.action.cap_cpu") {
                // SAFETY: os dois handles são válidos; um processo que recusa fica de fora.
                unsafe {
                    AssignProcessToJobObject(job.0, handle.0);
                }
            }
        }
        // O nome vive enquanto a raiz viver: um handle do job fica estacionado dentro dela.
        let mut parked = 0isize;
        // SAFETY: os handles são válidos; o handle duplicado pertence à raiz e não é fechado aqui.
        let ok = unsafe { DuplicateHandle(GetCurrentProcess(), job.0, root_handle.0, &mut parked, 0, 0, DUPLICATE_SAME_ACCESS) };
        if ok == 0 {
            let err = failed("pressure_be.action.store_cap");
            let _ = set_rate(&job, None);
            return Err(err);
        }
        Ok(name)
    }

    fn open(name: &str, access: u32) -> Result<Option<Job>, ControlError> {
        let wide_name = wide(name);
        // SAFETY: nome terminado em zero; um retorno 0 é tratado abaixo.
        let raw = unsafe { OpenJobObjectW(access, 0, wide_name.as_ptr()) };
        if raw == 0 {
            return if last_error() == NOT_FOUND { Ok(None) } else { Err(failed("pressure_be.action.reopen_cap")) };
        }
        Ok(Some(Job(raw)))
    }

    /// Tira o teto pelo nome. Um job que não existe mais (o processo terminou) conta como tirado.
    pub fn release(name: &str) -> Result<(), ControlError> {
        match open(name, JOB_OBJECT_ALL_ACCESS)? {
            Some(job) => set_rate(&job, None),
            None => Ok(()),
        }
    }

    /// O teto do job agora, em pontos percentuais da máquina (`None`: sem teto ou sem job).
    pub fn current(name: &str) -> Result<Option<u32>, ControlError> {
        let Some(job) = open(name, JOB_OBJECT_ALL_ACCESS)? else { return Ok(None) };
        let mut info = CpuRateControl { control_flags: 0, cpu_rate: 0 };
        let size = std::mem::size_of::<CpuRateControl>() as u32;
        let mut returned = 0u32;
        // SAFETY: o job é válido e `info` é do tamanho pedido.
        if unsafe { QueryInformationJobObject(job.0, CPU_RATE_CONTROL_CLASS, &mut info, size, &mut returned) } == 0 {
            return Err(failed("pressure_be.action.read_cap"));
        }
        let on = info.control_flags & CPU_RATE_CONTROL_ENABLE != 0;
        Ok(on.then_some(info.cpu_rate / 100))
    }
}

#[cfg(windows)]
pub use ffi::{cap, current, release};

#[cfg(not(windows))]
pub fn cap(_root: ProcessKey, _members: &[ProcessKey], _rate_pct: u32) -> Result<String, ControlError> {
    Err(ControlError::new(ControlErrorKind::Failed, "o Aioson OS Monitor só age no Windows"))
}

#[cfg(not(windows))]
pub fn release(_name: &str) -> Result<(), ControlError> {
    Ok(())
}

#[cfg(not(windows))]
pub fn current(_name: &str) -> Result<Option<u32>, ControlError> {
    Ok(None)
}
