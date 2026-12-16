use std::fs;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::project::DAY_MS;
use super::{Candidate, Locations, UnreadLocation, Work, protect, walker};
use crate::i18n;

pub const NPM: &str = "npm-debug-log";
pub const RUSTUP: &str = "rustup-partial";
pub const FIREFOX: &str = "firefox-update-log";

pub fn is_residue(rule: &str) -> bool {
    matches!(rule, NPM | RUSTUP | FIREFOX)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Residue {
    pub cutoff_ms: i64,
    pub verified: bool,
    #[serde(skip)]
    pub evidence: Option<Evidence>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    file_id: u64,
    modified_ms: i64,
    path: PathBuf,
}

fn matches_name(rule: &str, name: &str) -> bool {
    match rule {
        NPM => name.strip_suffix("-debug-0.log").is_some_and(|stamp| {
            let pattern = b"0000-00-00T00_00_00_000Z";
            stamp.len() == pattern.len()
                && stamp.bytes().zip(pattern).all(|(b, p)| {
                    if *p == b'0' {
                        b.is_ascii_digit()
                    } else {
                        b == *p
                    }
                })
        }),
        RUSTUP => name
            .strip_suffix(".partial")
            .is_some_and(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())),
        FIREFOX => name == "backup-update.log",
        _ => false,
    }
}

// Inspect each component before descending. A missing optional tool is normal.
fn exists(path: &Path, directory: bool) -> Result<bool, UnreadLocation> {
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component);
        match component {
            Component::Prefix(prefix) if prefix.as_os_str().eq_ignore_ascii_case("C:") => continue,
            Component::RootDir => continue,
            Component::Normal(_) if current.is_absolute() => (),
            _ => return Err(restricted(path)),
        }
        match fs::symlink_metadata(&current) {
            Ok(meta)
                if meta.file_attributes() & walker::ATTR_REPARSE_POINT != 0
                    || meta.is_dir() != (current != path || directory) =>
            {
                return Err(restricted(&current));
            }
            Ok(_) => (),
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(err) => return Err(UnreadLocation::from_error(&current, &err)),
        }
    }
    Ok(true)
}

fn restricted(path: &Path) -> UnreadLocation {
    UnreadLocation {
        path: path.display().to_string(),
        reason: i18n::t("scan.unread.residue_scope"),
    }
}

fn marker(rule: &str, dir: &Path) -> Result<bool, UnreadLocation> {
    let Some(base) = dir.parent() else {
        return Ok(false);
    };
    match rule {
        NPM if dir.ends_with(r"npm-cache\_logs") => exists(&base.join("_cacache"), true),
        RUSTUP if dir.ends_with(r".rustup\downloads") => exists(&base.join("settings.toml"), false),
        FIREFOX if dir.ends_with(r"Mozilla Firefox\updates") => {
            exists(&base.join("firefox.exe"), false)
        }
        _ => Ok(false),
    }
}

impl Evidence {
    pub fn matches(
        &self,
        rule: &str,
        path: &Path,
        entries: &[PathBuf],
        bytes: u64,
        now: i64,
        days: u32,
    ) -> bool {
        let Some(dir) = path.parent() else {
            return false;
        };
        if self.path != path
            || entries != [path]
            || self.modified_ms <= 0
            || self.modified_ms > now.saturating_sub(i64::from(days) * DAY_MS)
            || !exists(dir, true).unwrap_or(false)
            || !marker(rule, dir).unwrap_or(false)
        {
            return false;
        }
        walker::read_dir(dir).is_ok_and(|list| {
            list.iter().any(|entry| {
                !entry.is_dir()
                    && !entry.is_link()
                    && entry.file_id == self.file_id
                    && entry.modified_ms == self.modified_ms
                    && entry.size == bytes
                    && Some(entry.name.as_os_str()) == path.file_name()
                    && matches_name(rule, entry.name_str().unwrap_or_default())
            })
        })
    }
}

pub(super) fn collect(work: &mut Work<'_>, loc: &Locations, days: u32, items: &mut Vec<Candidate>) {
    let mut roots = vec![
        (NPM, loc.local_app_data.join(r"npm-cache\_logs")),
        (RUSTUP, loc.user_profile.join(r".rustup\downloads")),
    ];
    roots.extend(
        loc.program_files
            .iter()
            .map(|base| (FIREFOX, base.join(r"Mozilla Firefox\updates"))),
    );
    let cutoff = work.now_ms.saturating_sub(i64::from(days) * DAY_MS);
    let previous: Vec<_> = items
        .iter()
        .flat_map(|c| &c.entries)
        .map(|p| protect::normalize(&p.to_string_lossy()))
        .collect();
    for (rule, dir) in roots {
        if let Err(error) = scan_directory(work, items, &previous, rule, &dir, cutoff) {
            work.unread.push(error);
        }
    }
}

fn scan_directory(
    work: &mut Work<'_>,
    items: &mut Vec<Candidate>,
    previous: &[String],
    rule: &'static str,
    dir: &Path,
    cutoff: i64,
) -> Result<(), UnreadLocation> {
    if !exists(dir, true)? {
        return Ok(());
    }
    let verified = marker(rule, dir)?;
    let Some(entries) = work.list(dir) else {
        return Ok(());
    };
    for entry in entries {
        if !matches_name(rule, entry.name_str().unwrap_or_default()) {
            continue;
        }
        let path = dir.join(&entry.name);
        if entry.is_link() {
            work.unread.push(restricted(&path));
            continue;
        }
        if entry.is_dir() || entry.size == 0 || entry.modified_ms <= 0 || entry.modified_ms > cutoff
        {
            continue;
        }
        let key = protect::normalize(&path.to_string_lossy());
        if previous.iter().any(|base| protect::is_within(&key, base)) {
            continue;
        }
        let measure = work.measure_entry(dir, &entry);
        if measure.bytes == 0 {
            continue;
        }
        let mut item = Candidate::new(rule, &path, vec![path.clone()], &measure);
        let verified = verified && entry.file_id != 0;
        item.residue = Some(Residue {
            cutoff_ms: cutoff,
            verified,
            evidence: verified.then_some(Evidence {
                file_id: entry.file_id,
                modified_ms: entry.modified_ms,
                path,
            }),
        });
        if !verified {
            item.scan_protection = Some(i18n::t("scan.residue_unknown"));
        }
        items.push(item);
    }
    Ok(())
}
