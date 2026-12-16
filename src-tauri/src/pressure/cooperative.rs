//! A willing Pillow worker advertises only during its own idle interval.
//! Two fixed, local events. No executable input, process writes or injection.
use super::config::PressureConfig;
use super::control::ProcessKey;
use super::trees::{TreeKind, WorkTree};

pub fn eligible(tree: &WorkTree, cfg: &PressureConfig) -> bool {
    tree.kind == TreeKind::Work
        && tree.guard.is_none()
        && tree.never_touch.is_none()
        && tree.paused_until_ms.is_none()
        && tree.memory_bytes > 0
        && tree.members.iter().any(|m| {
            m.key.pid == tree.root_pid && m.key.started_at_s != 0 && m.key.started_at_s == tree.root_started_at_s
        })
        && tree.members.iter().all(|m| {
            m.key.started_at_s > 0
                && m.cpu_pct.is_finite()
                && !matches!(m.name.as_str(), "aioson-os-monitor.exe" | "aioson-play.exe")
                && !super::process_kind::DATABASES.contains(&m.name.as_str())
                && !super::process_kind::AGENT_EXES.contains(&m.name.as_str())
                && cfg
                    .never_touch_for(&m.name, m.exe.as_deref(), m.cwd.as_deref())
                    .is_none()
        })
}

pub fn candidate(tree: &WorkTree, cfg: &PressureConfig) -> Option<ProcessKey> {
    if !eligible(tree, cfg) || tree.members.len() != 1 {
        return None;
    }
    let root = &tree.members[0];
    (root.name == "python.exe"
        && root.cpu_pct < 0.1
        && root.disk_bytes < 64 * 1024
        && root.exe.as_ref()?.file_name()?.eq_ignore_ascii_case("python.exe"))
    .then_some(root.key)
}

#[cfg(windows)]
mod windows {
    use super::super::control::{ProcessHandle, open_checked};
    use super::ProcessKey;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> isize;
        fn SetEvent(event: isize) -> i32;
        fn WaitForSingleObject(handle: isize, ms: u32) -> u32;

    }

    fn event(prefix: &str, suffix: &str, access: u32) -> Option<ProcessHandle> {
        let name: Vec<u16> = format!("{prefix}.{suffix}").encode_utf16().chain([0]).collect();
        // SAFETY: NUL-terminated UTF-16 lives through the call. Handle closes via Drop.
        let handle = unsafe { OpenEventW(access, 0, name.as_ptr()) };
        if handle == 0 { None } else { Some(ProcessHandle(handle)) }
    }

    pub struct Offer {
        process: ProcessHandle,
        idle: ProcessHandle,
        done: ProcessHandle,
    }

    impl Offer {
        pub fn open(key: ProcessKey) -> Option<Self> {
            let process = open_checked(key, 0x100000, "Pillow").ok()?;
            let start = process.creation_ticks()?;
            if start / 10_000_000 != key.started_at_s + 11_644_473_600 {
                return None;
            }
            let prefix = format!(r"Local\Aioson.Pillow.12.3.0.{}.{start}", key.pid);
            let idle = event(&prefix, "idle", 2)?;
            let done = event(&prefix, "done", 0x100000)?;
            Some(Self { process, idle, done })
        }

        pub fn request(self) -> bool {
            // SAFETY: handles stay open and refer only to this offer. Wait off the sampler thread.
            unsafe {
                WaitForSingleObject(self.process.0, 0) == 258
                    && SetEvent(self.idle.0) != 0
                    && WaitForSingleObject(self.done.0, 500) == 0
            }
        }
    }
}

#[cfg(windows)]
pub use windows::Offer;

#[cfg(not(windows))]
pub struct Offer;
#[cfg(not(windows))]
impl Offer {
    pub fn open(_: ProcessKey) -> Option<Self> {
        None
    }
    pub fn request(self) -> bool {
        false
    }
}
