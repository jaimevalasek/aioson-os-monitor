//! Fixture compartilhada pelos testes de integração: uma árvore temporária com a forma de uma
//! máquina (`dev\` de projetos, `Users\dev\…`, `Windows\`) e utilitários de data, git e junção.
#![allow(dead_code)]
use std::fs::{self, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aioson_os_monitor_lib::quarantine::QuarantineTarget;
use aioson_os_monitor_lib::scan::{
    Candidate, Locations, ScanContext, ScanReport, SilentObserver, run_scan,
};

const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const DAY_SECS: u64 = 24 * 60 * 60;
static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

/// Acquire the lock during the destructive step, after the initial eligibility check.
pub struct LockOnStep {
    pub path: PathBuf,
    pub step: aioson_os_monitor_lib::batch::ItemStep,
    pub held: Option<fs::File>,
}

impl aioson_os_monitor_lib::batch::executor::BatchObserver for LockOnStep {
    fn changed(&mut self, view: &aioson_os_monitor_lib::batch::BatchView) {
        if self.held.is_none() && view.items.iter().any(|item| item.step == Some(self.step)) {
            self.held = Some(
                OpenOptions::new()
                    .read(true)
                    .share_mode(1)
                    .open(&self.path)
                    .unwrap(),
            );
        }
    }
}

/// Árvore temporária com a mesma forma de uma máquina: `dev\` (raiz de projetos), `Users\dev\…`, `Windows\`.
pub struct Fixture {
    pub base: PathBuf,
}

impl Fixture {
    pub fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let base = std::env::temp_dir().join(format!(
            "aioson-os-monitor-scan-{name}-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(base.join("dev")).unwrap();
        Self { base }
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.base.join(relative)
    }

    pub fn file(&self, relative: &str, bytes: usize) -> PathBuf {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, vec![b'x'; bytes]).unwrap();
        path
    }

    pub fn text(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    pub fn dir(&self, relative: &str) -> PathBuf {
        let path = self.path(relative);
        fs::create_dir_all(&path).unwrap();
        path
    }

    pub fn locations(&self) -> Locations {
        let profile = self.path(r"Users\dev");
        Locations::new(
            profile.clone(),
            profile.join(r"AppData\Local"),
            profile.join(r"AppData\Roaming"),
            self.path("Windows"),
            vec![self.path("Program Files")],
        )
    }

    pub fn context(&self) -> ScanContext {
        ScanContext {
            locations: self.locations(),
            roots: vec![self.path("dev").display().to_string()],
            protected_paths: Vec::new(),
            active_project_days: 14,
            now_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64,
        }
    }

    pub fn scan(&self) -> ScanReport {
        run_scan(&self.context(), &mut SilentObserver)
    }

    /// Destino da quarentena dentro da fixture, com a retenção padrão de 7 dias.
    pub fn quarantine_target(&self) -> QuarantineTarget {
        QuarantineTarget {
            dir: self.path(r"D\CleanDev\quarantine"),
            retention_days: 7,
        }
    }
}

/// Pasta num drive que não existe nesta máquina (o `D:` desconectado).
pub fn missing_drive_dir() -> PathBuf {
    let letter = (b'F'..=b'Z')
        .rev()
        .map(char::from)
        .find(|letter| fs::metadata(format!("{letter}:\\")).is_err())
        .expect("every drive letter is in use");
    PathBuf::from(format!(r"{letter}:\CleanDev\quarantine"))
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// Data de modificação de um arquivo ou pasta, N dias atrás.
pub fn set_age(path: &Path, days: u64) {
    let when = SystemTime::now() - Duration::from_secs(days * DAY_SECS);
    let file = OpenOptions::new()
        .write(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .unwrap();
    file.set_modified(when).unwrap();
}

/// Envelhece uma árvore inteira (pastas depois do conteúdo).
pub fn age_tree(path: &Path, days: u64) {
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            age_tree(&entry.unwrap().path(), days);
        }
    }
    set_age(path, days);
}

pub fn git(dir: &Path, args: &[&str], days_ago: u64) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        - days_ago * DAY_SECS;
    let date = format!("{secs} +0000");
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=fixture",
            "-c",
            "user.email=fixture@example.com",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

pub fn commit_repo(dir: &Path, days_ago: u64) {
    git(dir, &["init", "-q"], days_ago);
    git(dir, &["add", "-A"], days_ago);
    git(dir, &["commit", "-q", "-m", "fixture"], days_ago);
}

pub fn by_rule<'a>(report: &'a ScanReport, rule: &str) -> Vec<&'a Candidate> {
    report
        .candidates
        .iter()
        .filter(|c| c.rule == rule)
        .collect()
}

pub fn at<'a>(report: &'a ScanReport, path: &Path) -> Option<&'a Candidate> {
    let wanted = path.display().to_string();
    report.candidates.iter().find(|c| c.path == wanted)
}

/// Cria uma junção `link` → `target` (como o pnpm faz em `node_modules`).
pub fn junction(link: &Path, target: &Path) {
    let output = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "mklink /J failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// SID de "Todos": a negação vale para o usuário atual sem depender do nome.
pub const EVERYONE_SID: &str = "*S-1-1-0";
