//! CAP-scan: regras do catálogo do briefing (AC-09), proteção (AC-10), projeto ativo (AC-11),
//! links (AC-12), local sem permissão e lista vazia (AC-13) e raízes (RULE-14), sobre árvores de fixture.
mod common;

use std::fs::{self, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use aioson_os_monitor_lib::i18n;
use aioson_os_monitor_lib::scan::catalog::{self, Category};
use aioson_os_monitor_lib::scan::catalog_extended::HUGGINGFACE_CACHE;
use aioson_os_monitor_lib::scan::{Candidate, ScanContext, SilentObserver, apply_protection, run_scan, validate_roots};
use common::{EVERYONE_SID, Fixture, age_tree, at, by_rule, commit_repo, set_age};

fn paths_of(candidates: &[&Candidate]) -> Vec<String> {
    let mut paths: Vec<String> = candidates.iter().map(|c| c.path.clone()).collect();
    paths.sort();
    paths
}

/// AC-09
#[test]
fn ac09_cargo_target_needs_cachedir_tag_and_cargo_toml_in_parent() {
    let fx = Fixture::new("cargo");
    fx.text(r"dev\tagged\Cargo.toml", "[package]");
    fx.text(r"dev\tagged\target\CACHEDIR.TAG", "Signature: 8a477f597d28d172789f06886806bc55");
    fx.file(r"dev\tagged\target\debug\app.exe", 4096);
    fx.text(r"dev\untagged\Cargo.toml", "[package]");
    fx.file(r"dev\untagged\target\debug\app.exe", 4096);
    fx.text(r"dev\not-cargo\package.json", "{}");
    fx.text(r"dev\not-cargo\target\CACHEDIR.TAG", "Signature");

    let report = fx.scan();
    let found = by_rule(&report, catalog::CARGO_TARGET);
    assert_eq!(paths_of(&found), vec![fx.path(r"dev\tagged\target").display().to_string()]);
    assert_eq!(found[0].category, Category::Regenerable);
    assert!(found[0].size_bytes >= 4096);
}

/// AC-09
#[test]
fn ac09_node_modules_needs_package_json_in_parent_and_never_nests() {
    let fx = Fixture::new("node");
    fx.text(r"dev\web\package.json", "{}");
    fx.file(r"dev\web\node_modules\a\index.js", 100);
    fx.text(r"dev\web\node_modules\a\package.json", "{}");
    fx.file(r"dev\web\node_modules\a\node_modules\b\index.js", 100);
    fx.file(r"dev\orphan\node_modules\c\index.js", 100);
    fx.file(r"dev\vendor\node_modules\pkg\node_modules\z\index.js", 100);
    fx.text(r"dev\vendor\node_modules\pkg\package.json", "{}");
    fx.text(r"dev\tools\.vscode\extensions\ext\package.json", "{}");
    fx.file(r"dev\tools\.vscode\extensions\ext\node_modules\d\index.js", 100);

    let report = fx.scan();
    let found = by_rule(&report, catalog::NODE_MODULES);
    assert_eq!(paths_of(&found), vec![fx.path(r"dev\web\node_modules").display().to_string()]);
    assert_eq!(found[0].size_bytes, 202, "nested node_modules is measured inside its parent, not listed");
}

/// AC-09
#[test]
fn ac09_build_outputs_only_inside_projects_with_manifest() {
    let fx = Fixture::new("build");
    fx.text(r"dev\app\pyproject.toml", "[project]");
    fx.file(r"dev\app\dist\app.whl", 10);
    fx.file(r"dev\app\coverage\lcov.info", 10);
    fx.file(r"dev\app\test-results\run.json", 10);
    fx.file(r"dev\loose\dist\bundle.js", 10);

    let report = fx.scan();
    let expected: Vec<String> = ["dist", "coverage", "test-results"]
        .iter()
        .map(|name| fx.path(&format!(r"dev\app\{name}")).display().to_string())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(paths_of(&by_rule(&report, catalog::BUILD_OUTPUTS)), expected);
}

/// AC-09 (RULE-14)
#[test]
fn ac09_rule14_candidate_inside_candidate_is_not_listed() {
    let fx = Fixture::new("nested");
    fx.text(r"dev\app\package.json", "{}");
    fx.text(r"dev\app\dist\package.json", "{}");
    fx.file(r"dev\app\dist\node_modules\x\index.js", 10);
    fx.text(r"dev\app\dist\Cargo.toml", "[package]");
    fx.text(r"dev\app\dist\target\CACHEDIR.TAG", "Signature");

    let report = fx.scan();
    assert_eq!(paths_of(&report.candidates.iter().collect::<Vec<_>>()), vec![fx.path(r"dev\app\dist").display().to_string()]);
}

/// AC-09
#[test]
fn ac09_pnpm_store_prune_estimate_counts_hard_links_once() {
    let fx = Fixture::new("pnpm");
    let store = fx.path(r"Users\dev\AppData\Local\pnpm\store\v11\files");
    let shared = fx.file(r"Users\dev\AppData\Local\pnpm\store\v11\files\00\shared", 1000);
    fx.file(r"Users\dev\AppData\Local\pnpm\store\v11\files\01\orphan", 3000);
    fx.text(r"dev\web\package.json", "{}");
    let linked = fx.path(r"dev\web\node_modules\.pnpm\pkg@1\node_modules\pkg\index.js");
    fs::create_dir_all(linked.parent().unwrap()).unwrap();
    fs::hard_link(&shared, &linked).unwrap();
    fx.file(r"dev\web\node_modules\.modules.yaml", 50);
    assert!(store.is_dir());

    let report = fx.scan();
    let pnpm = by_rule(&report, catalog::PNPM_STORE);
    assert_eq!(pnpm.len(), 1);
    assert_eq!(pnpm[0].size_bytes, 3000, "only the file no node_modules links is reclaimed by the prune");
    assert_eq!(pnpm[0].total_bytes, Some(4000));
    assert_eq!(pnpm[0].via, Some("pnpm store prune"));
    let node = at(&report, &fx.path(r"dev\web\node_modules")).unwrap();
    assert_eq!(node.size_bytes, 50, "the hard-linked file already counted in the store is not counted again");

    let empty = Fixture::new("pnpm-missing");
    fx.dir(r"Users\dev\AppData\Local\pnpm\bin");
    assert!(by_rule(&empty.scan(), catalog::PNPM_STORE).is_empty());
}

/// AC-09
#[test]
fn ac09_playwright_keeps_the_newest_version_of_each_browser() {
    let fx = Fixture::new("playwright");
    for name in ["chromium-1217", "chromium-1255", "chromium_headless_shell-1255", "ffmpeg-1011"] {
        fx.file(&format!(r"Users\dev\AppData\Local\ms-playwright\{name}\bin"), 500);
    }
    fx.file(r"Users\dev\AppData\Local\ms-playwright\.links\abc", 10);

    let report = fx.scan();
    let found = by_rule(&report, catalog::PLAYWRIGHT_BROWSERS);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].entry_count, 1);
    assert_eq!(found[0].size_bytes, 500);
    assert_eq!(found[0].label.as_deref(), Some("versões antigas: chromium-1217"));

    let single = Fixture::new("playwright-single");
    single.file(r"Users\dev\AppData\Local\ms-playwright\chromium-1255\bin", 500);
    assert!(by_rule(&single.scan(), catalog::PLAYWRIGHT_BROWSERS).is_empty());
}

/// AC-09
#[test]
fn ac09_cargo_registry_lists_cache_and_src_but_never_index() {
    let fx = Fixture::new("registry");
    fx.file(r"Users\dev\.cargo\registry\cache\index.crates.io\serde.crate", 300);
    fx.file(r"Users\dev\.cargo\registry\src\index.crates.io\serde\lib.rs", 200);
    fx.file(r"Users\dev\.cargo\registry\index\index.crates.io\config.json", 100);

    let report = fx.scan();
    let registry = fx.path(r"Users\dev\.cargo\registry");
    assert_eq!(
        paths_of(&by_rule(&report, catalog::CARGO_REGISTRY)),
        vec![registry.join("cache").display().to_string(), registry.join("src").display().to_string()]
    );
}

/// AC-09
#[test]
fn ac09_user_temp_lists_only_items_older_than_7_days() {
    let fx = Fixture::new("temp");
    let old_dir = fx.file(r"Users\dev\AppData\Local\Temp\installer-old\setup.msi", 700);
    let old_file = fx.file(r"Users\dev\AppData\Local\Temp\old.log", 70);
    fx.file(r"Users\dev\AppData\Local\Temp\fresh\note.txt", 7);
    fx.file(r"Users\dev\AppData\Local\Temp\mixed\old.bin", 9);
    age_tree(old_dir.parent().unwrap(), 10);
    set_age(&old_file, 10);
    set_age(&fx.path(r"Users\dev\AppData\Local\Temp\mixed\old.bin"), 10);

    let report = fx.scan();
    let found = by_rule(&report, catalog::USER_TEMP);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].entry_count, 2, "installer-old and old.log only; fresh and mixed stay");
    assert_eq!(found[0].size_bytes, 770);
    assert_eq!(found[0].older_than_days, Some(7));
}

/// AC-09
#[test]
fn ac09_windows_temp_lists_temp_and_update_downloads_only() {
    let fx = Fixture::new("wintemp");
    fx.file(r"Windows\Temp\a.tmp", 40);
    fx.file(r"Windows\SoftwareDistribution\Download\abc\update.cab", 60);
    fx.file(r"Windows\Logs\cbs.log", 80);

    let report = fx.scan();
    let windows = fx.path("Windows");
    assert_eq!(
        paths_of(&by_rule(&report, catalog::WINDOWS_TEMP)),
        vec![
            windows.join(r"SoftwareDistribution\Download").display().to_string(),
            windows.join("Temp").display().to_string()
        ]
    );
}

/// AC-09
#[test]
fn ac09_rustup_lists_toolchains_that_no_project_nor_the_default_uses() {
    let fx = Fixture::new("rustup");
    fx.text(r"Users\dev\.rustup\settings.toml", "version = \"12\"\ndefault_toolchain = \"stable-x86_64-pc-windows-msvc\"\n\n[overrides]\n");
    for name in ["stable-x86_64-pc-windows-msvc", "1.89.0-x86_64-pc-windows-msvc", "1.95.0-x86_64-pc-windows-msvc"] {
        fx.file(&format!(r"Users\dev\.rustup\toolchains\{name}\bin\rustc.exe"), 100);
    }
    fx.text(r"dev\pinned\Cargo.toml", "[package]");
    fx.text(r"dev\pinned\rust-toolchain.toml", "[toolchain]\nchannel = \"1.95.0\"\n");

    let report = fx.scan();
    let found = by_rule(&report, catalog::RUSTUP_OLD_TOOLCHAINS);
    assert_eq!(paths_of(&found), vec![fx.path(r"Users\dev\.rustup\toolchains\1.89.0-x86_64-pc-windows-msvc").display().to_string()]);
    assert_eq!(found[0].category, Category::Uncertain);
    assert!(!found[0].is_recommended);

    let unknown_default = Fixture::new("rustup-no-settings");
    unknown_default.file(r"Users\dev\.rustup\toolchains\1.89.0-x86_64-pc-windows-msvc\bin\rustc.exe", 100);
    assert!(by_rule(&unknown_default.scan(), catalog::RUSTUP_OLD_TOOLCHAINS).is_empty());
}

/// AC-09
#[test]
fn ac09_codex_sessions_older_than_30_days_are_uncertain() {
    let fx = Fixture::new("codex");
    fx.file(r"Users\dev\.codex\sessions\2026\08\01\rollout-a.jsonl", 900);
    fx.file(r"Users\dev\.codex\sessions\2026\12\03\rollout-b.jsonl", 100);
    fx.text(r"Users\dev\.codex\auth.json", "{}");
    age_tree(&fx.path(r"Users\dev\.codex\sessions\2026\08"), 60);

    let report = fx.scan();
    let found = by_rule(&report, catalog::CODEX_SESSIONS);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].entry_count, 1, "the whole old month goes as one entry");
    assert_eq!(found[0].size_bytes, 900);
    assert_eq!(found[0].category, Category::Uncertain);
    assert!(!found[0].is_recommended);
}

/// AC-10
#[test]
fn ac10_claude_transcripts_skip_memory_which_is_listed_as_protected() {
    let fx = Fixture::new("claude");
    fx.file(r"Users\dev\.claude\projects\p1\old.jsonl", 500);
    fx.file(r"Users\dev\.claude\projects\p1\memory\MEMORY.md", 40);
    fx.file(r"Users\dev\.claude\projects\p1\new.jsonl", 60);
    fx.file(r"Users\dev\.claude\projects\p2\old2.jsonl", 300);
    fx.text(r"Users\dev\.claude\settings.json", "{}");
    set_age(&fx.path(r"Users\dev\.claude\projects\p1\old.jsonl"), 45);
    age_tree(&fx.path(r"Users\dev\.claude\projects\p1\memory"), 45);
    age_tree(&fx.path(r"Users\dev\.claude\projects\p2"), 45);

    let report = fx.scan();
    let transcripts = by_rule(&report, catalog::CLAUDE_TRANSCRIPTS);
    assert_eq!(transcripts.len(), 1);
    assert_eq!(transcripts[0].size_bytes, 800, "p1\\old.jsonl and the whole p2; memory never counted");
    assert_eq!(transcripts[0].entry_count, 2);

    let memory = by_rule(&report, catalog::PROTECTED_PATH);
    assert_eq!(memory.len(), 1);
    assert_eq!(memory[0].category, Category::Protected);
    assert!(memory[0].protection.as_deref().unwrap().contains("Memória persistente do Claude Code"));
    assert!(!memory[0].is_recommended);
}

/// AC-09
#[test]
fn ac09_stray_path_dirs_only_inside_projects() {
    let fx = Fixture::new("stray");
    fx.text(r"dev\online\package.json", "{}");
    fx.file("dev\\online\\C\u{F03A}\\Program Files\\Git\\home\\x.txt", 12);
    fx.file(r"dev\online\Program Files\a.txt", 5);
    fx.file("dev\\C\u{F03A}\\loose.txt", 5);

    let report = fx.scan();
    let found = by_rule(&report, catalog::STRAY_PATH_DIRS);
    assert_eq!(
        paths_of(&found),
        vec![
            fx.path("dev\\online\\C\u{F03A}").display().to_string(),
            fx.path(r"dev\online\Program Files").display().to_string()
        ]
    );
    assert!(found.iter().all(|c| c.category == Category::Uncertain && !c.is_recommended));
}

/// AC-10
#[test]
fn ac10_release_artifacts_is_protected_and_never_recommended() {
    let fx = Fixture::new("release");
    fx.text(r"dev\play\package.json", "{}");
    fx.file(r"dev\play\release-artifacts\setup-1.0.exe", 2000);
    fx.file(r"dev\notes\release-artifacts\x.exe", 10);

    let report = fx.scan();
    let found = by_rule(&report, catalog::RELEASE_ARTIFACTS);
    assert_eq!(paths_of(&found), vec![fx.path(r"dev\play\release-artifacts").display().to_string()]);
    assert_eq!(found[0].category, Category::Protected);
    assert!(found[0].protection.is_some());
    assert!(!found[0].is_recommended);
}

/// AC-09
#[test]
fn ac09_docker_rules_are_special_operations_outside_the_review_batch() {
    for id in [catalog::DOCKER_PRUNE, catalog::DOCKER_VHDX_COMPACT] {
        assert_eq!(catalog::rule(id).category, Category::Special);
    }
    let fx = Fixture::new("docker");
    let custom = fx.path(r"WSL\DockerDesktopData");
    fx.text(
        r"Users\dev\AppData\Roaming\Docker\settings-store.json",
        &serde_json::json!({ "CustomWslDistroDir": custom.display().to_string() }).to_string(),
    );
    fx.file(r"WSL\DockerDesktopData\disk\docker_data.vhdx", 4321);
    let report = fx.scan();
    let disk = report.docker_disk.clone().expect("vhdx found through CustomWslDistroDir");
    assert_eq!(disk.path, custom.join(r"disk\docker_data.vhdx").display().to_string());
    assert_eq!(disk.size_bytes, 4321);
    assert!(report.candidates.iter().all(|c| catalog::rule(c.rule).category != Category::Special));

    let default_place = Fixture::new("docker-default");
    default_place.file(r"Users\dev\AppData\Local\Docker\wsl\disk\docker_data.vhdx", 99);
    assert_eq!(default_place.scan().docker_disk.unwrap().size_bytes, 99);

    let none = Fixture::new("docker-none");
    none.text(r"Users\dev\AppData\Roaming\Docker\settings-store.json", "{}");
    assert!(none.scan().docker_disk.is_none());
}

/// AC-10
#[test]
fn ac10_candidate_containing_git_is_protected_with_the_reason() {
    let fx = Fixture::new("dist-git");
    fx.text(r"dev\site\package.json", "{}");
    fx.file(r"dev\site\dist\index.html", 30);
    fx.text(r"dev\site\dist\.git\HEAD", "ref: refs/heads/gh-pages");

    let report = fx.scan();
    let dist = at(&report, &fx.path(r"dev\site\dist")).unwrap();
    assert_eq!(dist.category, Category::Protected);
    assert_eq!(dist.rule_category, Category::Regenerable);
    assert_eq!(dist.protection.as_deref(), Some("Contém .git: repositório git."));
    assert!(!dist.is_user_protected, "built-in protections cannot be removed");
    assert!(!dist.is_recommended);
}

/// AC-10
#[test]
fn ac10_target_with_a_user_protected_subfolder_is_protected() {
    let fx = Fixture::new("user-protected");
    fx.text(r"dev\svc\Cargo.toml", "[package]");
    fx.text(r"dev\svc\target\CACHEDIR.TAG", "Signature");
    fx.file(r"dev\svc\target\release\keep\bundle.zip", 50);
    let mut context = fx.context();
    let kept = fx.path(r"dev\svc\target\release\keep");
    context.protected_paths = vec![kept.display().to_string()];

    let report = run_scan(&context, &mut SilentObserver);
    let target = at(&report, &fx.path(r"dev\svc\target")).unwrap();
    assert_eq!(target.category, Category::Protected);
    assert!(target.protection.as_deref().unwrap().starts_with(r"Contém release\keep"), "{:?}", target.protection);
}

/// AC-10
#[test]
fn ac10_sqlite_in_use_inside_a_candidate_protects_it() {
    let fx = Fixture::new("sqlite");
    fx.text(r"dev\api\package.json", "{}");
    let db = fx.file(r"dev\api\coverage\runtime.sqlite", 64);
    let _held = OpenOptions::new().read(true).write(true).share_mode(0).open(&db).unwrap();

    let report = fx.scan();
    let coverage = at(&report, &fx.path(r"dev\api\coverage")).unwrap();
    assert_eq!(coverage.category, Category::Protected);
    assert_eq!(coverage.protection.as_deref(), Some("Contém runtime.sqlite: banco SQLite em uso."));
}

/// AC-12
#[test]
fn ac12_measurement_never_enters_junctions() {
    let fx = Fixture::new("junction");
    fx.text(r"dev\web\package.json", "{}");
    fx.file(r"dev\web\node_modules\own.js", 10);
    let outside = fx.file(r"shared\big.bin", 5000);
    let link = fx.path(r"dev\web\node_modules\linked");
    let status = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&link)
        .arg(outside.parent().unwrap())
        .output()
        .unwrap();
    assert!(status.status.success(), "mklink /J failed: {}", String::from_utf8_lossy(&status.stderr));

    let report = fx.scan();
    let node = at(&report, &fx.path(r"dev\web\node_modules")).unwrap();
    assert_eq!(node.size_bytes, 10, "the junction target is never measured");
    assert!(outside.is_file());
}

/// AC-11
#[test]
fn ac11_recent_git_project_is_active_and_not_preselected() {
    let fx = Fixture::new("active");
    fx.text(r"dev\busy\package.json", "{}");
    fx.file(r"dev\busy\src\index.ts", 10);
    fx.file(r"dev\busy\node_modules\x\index.js", 10);
    commit_repo(&fx.path(r"dev\busy"), 0);
    fx.text(r"dev\idle\package.json", "{}");
    fx.file(r"dev\idle\src\index.ts", 10);
    fx.file(r"dev\idle\node_modules\y\index.js", 10);
    commit_repo(&fx.path(r"dev\idle"), 40);
    for entry in ["package.json", "src"] {
        age_tree(&fx.path(&format!(r"dev\idle\{entry}")), 40);
    }

    let report = fx.scan();
    let busy = at(&report, &fx.path(r"dev\busy\node_modules")).unwrap();
    assert!(busy.is_active);
    assert!(!busy.is_recommended, "active projects never come preselected");
    let project = busy.project.as_ref().unwrap();
    assert_eq!(project.name, "busy");
    assert!(project.last_commit_ms.is_some());

    let idle = at(&report, &fx.path(r"dev\idle\node_modules")).unwrap();
    assert!(!idle.is_active);
    assert!(idle.is_recommended, "regenerable item of an inactive project comes preselected");
}

/// AC-11
#[test]
fn ac11_project_without_git_is_active_by_a_recent_file() {
    let fx = Fixture::new("mtime");
    fx.text(r"dev\loose\Cargo.toml", "[package]");
    fx.file(r"dev\loose\src\main.rs", 10);
    fx.text(r"dev\loose\target\CACHEDIR.TAG", "Signature");
    fx.file(r"dev\loose\target\debug\x", 10);
    fx.text(r"dev\old\Cargo.toml", "[package]");
    fx.file(r"dev\old\src\main.rs", 10);
    fx.text(r"dev\old\target\CACHEDIR.TAG", "Signature");
    fx.file(r"dev\old\target\debug\x", 10);
    age_tree(&fx.path(r"dev\old\src"), 20);
    set_age(&fx.path(r"dev\old\Cargo.toml"), 20);

    let report = fx.scan();
    assert!(at(&report, &fx.path(r"dev\loose\target")).unwrap().is_active);
    assert!(!at(&report, &fx.path(r"dev\old\target")).unwrap().is_active, "build output dates do not count as project activity");
}

/// AC-11
#[test]
fn ac11_target_of_a_subproject_belongs_to_the_git_repository() {
    let fx = Fixture::new("subproject");
    fx.text(r"dev\play\package.json", "{}");
    fx.text(r"dev\play\src-tauri\Cargo.toml", "[package]");
    fx.text(r"dev\play\src-tauri\target\CACHEDIR.TAG", "Signature");
    fx.file(r"dev\play\src-tauri\target\debug\x", 10);
    commit_repo(&fx.path(r"dev\play"), 1);

    let report = fx.scan();
    let target = at(&report, &fx.path(r"dev\play\src-tauri\target")).unwrap();
    assert_eq!(target.project.as_ref().unwrap().name, "play");
    assert!(target.is_active);
}

/// AC-13
#[test]
fn ac13_unreadable_folder_is_reported_and_the_scan_continues() {
    let fx = Fixture::new("denied");
    let locked = fx.dir(r"dev\locked");
    fx.file(r"dev\locked\secret.txt", 5);
    fx.text(r"dev\web\package.json", "{}");
    fx.file(r"dev\web\node_modules\x.js", 5);
    let deny = Command::new("icacls").arg(&locked).args(["/deny", &format!("{EVERYONE_SID}:(RD)")]).output().unwrap();
    assert!(deny.status.success(), "icacls failed: {}", String::from_utf8_lossy(&deny.stdout));

    let report = fx.scan();
    let _ = Command::new("icacls").arg(&locked).args(["/remove:d", EVERYONE_SID]).output();

    let unread = report.unread.iter().find(|u| u.path == locked.display().to_string()).expect("locked folder listed as unread");
    assert_eq!(unread.reason, "sem permissão de leitura");
    assert!(at(&report, &fx.path(r"dev\web\node_modules")).is_some());
}

/// AC-13
#[test]
fn ac13_nothing_to_clean_gives_an_empty_list() {
    let fx = Fixture::new("empty");
    fx.text(r"dev\notes\readme.md", "nada aqui");
    let report = fx.scan();
    assert!(report.candidates.is_empty());
    assert_eq!(report.roots, vec![fx.path("dev").display().to_string()]);
}

/// AC-09 (RULE-14)
#[test]
fn rule14_roots_outside_c_inside_appdata_or_overlapping_are_refused() {
    let fx = Fixture::new("roots");
    let projects = fx.dir("dev");
    let inner = fx.dir(r"dev\inner");
    let appdata = fx.dir(r"Users\dev\AppData\Local\stuff");
    let roots = vec![
        projects.display().to_string(),
        inner.display().to_string(),
        appdata.display().to_string(),
        r"D:\projects".to_string(),
        fx.path("missing").display().to_string(),
    ];
    let (accepted, refused) = validate_roots(&roots, &fx.locations());
    assert_eq!(accepted, vec![projects]);
    let reasons: Vec<&str> = refused.iter().map(|r| r.reason.as_str()).collect();
    assert_eq!(
        reasons,
        vec![
            "a raiz sobrepõe outra raiz",
            "a raiz não pode ficar em Windows, Program Files, AppData nem nos locais do catálogo",
            "a raiz precisa ficar no C:",
            "a pasta não existe"
        ]
    );
}

/// AC-22
#[test]
fn ac22_ignore_always_path_protects_the_candidate_and_undo_restores_it() {
    let fx = Fixture::new("ignore-always");
    fx.text(r"dev\web\package.json", "{}");
    fx.file(r"dev\web\node_modules\x.js", 5);
    age_tree(&fx.path(r"dev\web"), 30);
    let mut report = fx.scan();
    let path = fx.path(r"dev\web\node_modules").display().to_string();
    assert!(at(&report, Path::new(&path)).unwrap().is_recommended);

    apply_protection(&mut report.candidates, std::slice::from_ref(&path));
    let protected = at(&report, Path::new(&path)).unwrap();
    assert_eq!(protected.category, Category::Protected);
    assert!(protected.is_user_protected);
    assert!(!protected.is_recommended);

    apply_protection(&mut report.candidates, &[]);
    let restored = at(&report, Path::new(&path)).unwrap();
    assert_eq!(restored.category, Category::Regenerable);
    assert!(restored.is_recommended);
}

// ---------- app-i18n: regras, motivos e rótulos da varredura no idioma em uso ----------

/// Rótulos que são nomes de ferramenta ou de pasta e ficam iguais nos dois idiomas (RULE-app-i18n-04).
const SAME_LABEL_RULES: &[&str] = &[catalog::NODE_MODULES, catalog::RELEASE_ARTIFACTS, catalog::DOCKER_PRUNE];

/// AC-app-i18n-06: cada regra tem rótulo, explicação, custo e ação nos dois arquivos, e o inglês é
/// outro texto (nunca a chave crua nem o português).
#[test]
fn ac_app_i18n_06_every_rule_text_exists_in_both_languages() {
    for rule in catalog::all_rules() {
        for field in catalog::RULE_TEXT_FIELDS {
            let key = rule.text_key(field);
            assert!(i18n::catalog().has_key(&key), "pt-BR.json has {key}");
            let pt = i18n::with_language("pt-BR", || i18n::t(&key));
            let en = i18n::with_language("en", || i18n::t(&key));
            assert_ne!(en, key, "{key} has an English text");
            if field == "label" && SAME_LABEL_RULES.contains(&rule.id) {
                assert_eq!(en, pt, "{key} is a name and stays the same");
            } else {
                assert_ne!(en, pt, "{key} is translated");
            }
        }
    }
}

/// AC-app-i18n-06: em inglês, a lista de regras enviada às telas, o motivo de proteção, o rótulo do
/// item e a recusa de uma raiz saem em inglês; em pt-BR, os textos de hoje.
#[test]
fn ac_app_i18n_06_an_english_scan_shows_rules_reasons_labels_and_refusals_in_english() {
    let fx = Fixture::new("i18n-scan");
    fx.text(r"dev\site\package.json", "{}");
    fx.file(r"dev\site\dist\index.html", 30);
    fx.text(r"dev\site\dist\.git\HEAD", "ref: refs/heads/gh-pages");
    for name in ["chromium-1217", "chromium-1255"] {
        fx.file(&format!(r"Users\dev\AppData\Local\ms-playwright\{name}\bin"), 500);
    }

    let report = i18n::with_language("en", || fx.scan());
    let dist = at(&report, &fx.path(r"dev\site\dist")).unwrap();
    assert_eq!(dist.protection.as_deref(), Some("Contains .git: git repository."));
    let playwright = by_rule(&report, catalog::PLAYWRIGHT_BROWSERS);
    assert_eq!(playwright[0].label.as_deref(), Some("old versions: chromium-1217"));

    let rules = i18n::with_language("en", || serde_json::to_value(report.rules).unwrap());
    let cargo = rules.as_array().unwrap().iter().find(|r| r["id"] == catalog::CARGO_TARGET).unwrap();
    assert_eq!(cargo["sourceLabel"], "Cargo target");
    assert_eq!(cargo["action"], "Deletes the folder for good.");
    assert_eq!(cargo["regenCost"], "The next cargo build recompiles the project from scratch: from seconds to several minutes, depending on the project.");
    let rules_pt = i18n::with_language("pt-BR", || serde_json::to_value(report.rules).unwrap());
    let cargo_pt = rules_pt.as_array().unwrap().iter().find(|r| r["id"] == catalog::CARGO_TARGET).unwrap();
    assert_eq!(cargo_pt["sourceLabel"], "target do Cargo");
    assert_eq!(cargo_pt["action"], "Apaga a pasta de vez.");

    let roots = vec![r"D:\projects".to_string(), fx.path("missing").display().to_string()];
    let (_, refused) = i18n::with_language("en", || validate_roots(&roots, &fx.locations()));
    let reasons: Vec<&str> = refused.iter().map(|r| r.reason.as_str()).collect();
    assert_eq!(reasons, vec!["the root must be on C:", "the folder does not exist"]);
}

/// AC-app-i18n-15: caminhos, nomes de ferramenta e comandos aparecem iguais nos dois idiomas.
#[test]
fn ac_app_i18n_15_paths_tool_names_and_commands_are_the_same_in_both_languages() {
    let fx = Fixture::new("i18n-names");
    fx.text(r"dev\site\package.json", "{}");
    fx.file(r"dev\site\dist\index.html", 30);
    fx.text(r"dev\site\dist\.git\HEAD", "ref: refs/heads/gh-pages");

    let pt = fx.scan();
    let en = i18n::with_language("en", || fx.scan());
    let dist = fx.path(r"dev\site\dist");
    assert_eq!(at(&pt, &dist).unwrap().path, at(&en, &dist).unwrap().path);
    assert!(at(&pt, &dist).unwrap().protection.as_deref().unwrap().contains(".git"));
    assert!(at(&en, &dist).unwrap().protection.as_deref().unwrap().contains(".git"));

    let pnpm = catalog::rule(catalog::PNPM_STORE);
    for tag in ["pt-BR", "en"] {
        i18n::with_language(tag, || {
            assert!(pnpm.action().contains("pnpm store prune"), "{tag}: {}", pnpm.action());
            assert!(catalog::rule(catalog::CARGO_TARGET).source_label().contains("Cargo"));
            assert_eq!(catalog::rule(catalog::NODE_MODULES).source_label(), "node_modules");
            assert!(catalog::rule(HUGGINGFACE_CACHE).explanation().contains(r"%USERPROFILE%\.cache\huggingface"));
        });
    }
}

/// Medição na máquina real (fora da suíte): `cargo test --release --test scan_rules -- --ignored --nocapture`.
#[test]
#[ignore = "scans the real dev folder and catalog locations of this machine"]
fn real_machine_scan_summary() {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
    let context = ScanContext::from_settings(&aioson_os_monitor_lib::settings::Settings::default(), now).unwrap();
    let report = run_scan(&context, &mut SilentObserver);
    let gb = |bytes: u64| bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    println!("duration: {} ms, candidates: {}, unread: {}", report.duration_ms, report.candidates.len(), report.unread.len());
    for c in report.candidates.iter().take(40) {
        println!(
            "{:>8.2} GB {:<22} {:<11?} active={} rec={} {} {}",
            gb(c.size_bytes),
            c.rule,
            c.category,
            c.is_active,
            c.is_recommended,
            c.path,
            c.protection.as_deref().unwrap_or("")
        );
    }
    for u in &report.unread {
        println!("unread: {} ({})", u.path, u.reason);
    }
    if let Some(disk) = &report.docker_disk {
        println!("docker: {} {:.2} GB", disk.path, gb(disk.size_bytes));
    }
}
