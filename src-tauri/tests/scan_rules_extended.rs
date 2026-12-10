//! CAP-scan, AC-09: cada regra do catálogo ampliado pela pesquisa encontra o seu padrão (fixture
//! positiva) e deixa de fora o que parece com ele mas é dado real (fixture negativa).
mod common;

use std::path::PathBuf;

use aioson_os_monitor_lib::batch::actions::tool_command;
use aioson_os_monitor_lib::scan::catalog::{self, Category};
use aioson_os_monitor_lib::scan::catalog_extended::{self as ext, extension_old_versions, parse_extension_dir};
use aioson_os_monitor_lib::scan::{Candidate, ScanReport, SilentObserver, run_scan, validate_roots};
use common::{Fixture, age_tree, by_rule, junction, set_age};

const LOCAL: &str = r"Users\dev\AppData\Local";
const ROAMING: &str = r"Users\dev\AppData\Roaming";

fn local(rel: &str) -> String {
    format!(r"{LOCAL}\{rel}")
}

fn roaming(rel: &str) -> String {
    format!(r"{ROAMING}\{rel}")
}

fn profile(rel: &str) -> String {
    format!(r"Users\dev\{rel}")
}

/// Entradas do item, relativas à fixture e ordenadas.
fn entries_of(fx: &Fixture, candidate: &Candidate) -> Vec<String> {
    let mut entries: Vec<String> = candidate
        .entries
        .iter()
        .map(|p| p.strip_prefix(&fx.base).unwrap().display().to_string())
        .collect();
    entries.sort();
    entries
}

fn only<'a>(report: &'a ScanReport, rule: &str) -> &'a Candidate {
    let found = by_rule(report, rule);
    assert_eq!(found.len(), 1, "{rule}: {:?}", found.iter().map(|c| &c.path).collect::<Vec<_>>());
    found[0]
}

fn sorted(items: &[&str]) -> Vec<String> {
    let mut items: Vec<String> = items.iter().map(|s| s.to_string()).collect();
    items.sort();
    items
}

/// AC-09
#[test]
fn ac09_every_research_rule_is_in_the_catalog_with_the_prd_category() {
    let regenerable = [
        ext::BROWSER_DISK_CACHES,
        ext::VSCODE_FAMILY_CACHES,
        ext::ELECTRON_UPDATER_PENDING,
        ext::VSCODE_REMOTE_WSL_SERVER_TARBALLS,
        ext::TAURI_WEBVIEW2_CACHES,
        ext::SQUIRREL_TEMP,
        ext::CODEX_AUX,
        ext::PACKAGE_MANAGER_CACHES,
        ext::DEV_DOWNLOAD_CACHES,
        ext::WINDOWS_CRASH_DUMPS,
    ];
    let uncertain = [
        ext::CLI_AGENT_OLD_VERSIONS,
        ext::JETBRAINS_SYSTEM_DIRS,
        ext::USER_ROOT_TEMP_DIRS,
        ext::VSCODE_EXTENSION_OLD_VERSIONS,
        ext::HUGGINGFACE_CACHE,
    ];
    for id in regenerable {
        assert_eq!(catalog::rule(id).category, Category::Regenerable, "{id}");
    }
    for id in uncertain {
        assert_eq!(catalog::rule(id).category, Category::Uncertain, "{id}");
    }
    let fx = Fixture::new("ext-catalog");
    let ids: Vec<&str> = fx.scan().rules.iter().map(|r| r.id).collect();
    for id in regenerable.iter().chain(&uncertain) {
        assert!(ids.contains(id), "{id} missing from the report rules");
    }
    assert!(ids.contains(&catalog::CARGO_TARGET), "briefing rules stay in the report");
}

/// AC-09
#[test]
fn ac09_browser_caches_take_only_cache_folders_of_each_profile() {
    let fx = Fixture::new("ext-browser");
    fx.file(&local(r"Google\Chrome\User Data\Default\Cache\Cache_Data\data_1"), 4096);
    fx.file(&local(r"Google\Chrome\User Data\Profile 1\Code Cache\js\index"), 2048);
    fx.file(&local(r"Google\Chrome\User Data\Default\History"), 4096);
    fx.file(&local(r"Google\Chrome\User Data\Default\Local Storage\leveldb\000003.log"), 4096);
    fx.file(&local(r"Mozilla\Firefox\Profiles\abc.default-release\cache2\entries\E1"), 1024);
    fx.file(&local(r"Mozilla\Firefox\Profiles\abc.default-release\places.sqlite"), 1024);
    let report = fx.scan();
    let browsers = by_rule(&report, ext::BROWSER_DISK_CACHES);
    assert_eq!(browsers.len(), 2);
    let chrome = browsers.iter().find(|c| c.label.as_deref() == Some("Chrome")).unwrap();
    assert_eq!(
        entries_of(&fx, chrome),
        sorted(&[&local(r"Google\Chrome\User Data\Default\Cache"), &local(r"Google\Chrome\User Data\Profile 1\Code Cache")])
    );
    assert_eq!(chrome.size_bytes, 4096 + 2048);
    assert!(chrome.is_recommended, "regenerable cache comes pre-selected");
    let firefox = browsers.iter().find(|c| c.label.as_deref() == Some("Firefox")).unwrap();
    assert_eq!(entries_of(&fx, firefox), vec![local(r"Mozilla\Firefox\Profiles\abc.default-release\cache2")]);
}

/// AC-09
#[test]
fn ac09_editor_caches_never_take_history_global_storage_or_backups() {
    let fx = Fixture::new("ext-editor");
    fx.file(&roaming(r"Code\Cache\Cache_Data\f_000001"), 1000);
    fx.file(&roaming(r"Code\CachedData\abc\chrome\js\x"), 1000);
    fx.file(&roaming(r"Code\logs\20261201\main.log"), 1000);
    fx.file(&roaming(r"Code\User\History\-1a2b\entries.json"), 1000);
    fx.file(&roaming(r"Code\User\globalStorage\state.vscdb"), 1000);
    fx.file(&roaming(r"Code\Backups\workspaces.json"), 1000);
    fx.file(&roaming(r"Notepad\Cache\x"), 1000);
    let report = fx.scan();
    let code = only(&report, ext::VSCODE_FAMILY_CACHES);
    assert_eq!(code.label.as_deref(), Some("Code"));
    assert_eq!(entries_of(&fx, code), sorted(&[&roaming(r"Code\Cache"), &roaming(r"Code\CachedData"), &roaming(r"Code\logs")]));
}

/// AC-09
#[test]
fn ac09_updater_takes_installer_and_pending_only_in_updater_folders() {
    let fx = Fixture::new("ext-updater");
    fx.file(&local(r"obsidian-updater\installer.exe"), 5000);
    fx.file(&local(r"obsidian-updater\pending\temp-Obsidian.exe"), 5000);
    fx.file(&local(r"obsidian-updater\notes.txt"), 100);
    fx.file(&local(r"obsidian\installer.exe"), 5000);
    let report = fx.scan();
    let updater = only(&report, ext::ELECTRON_UPDATER_PENDING);
    assert_eq!(updater.label.as_deref(), Some("obsidian-updater"));
    assert_eq!(entries_of(&fx, updater), sorted(&[&local(r"obsidian-updater\installer.exe"), &local(r"obsidian-updater\pending")]));
}

/// AC-09
#[test]
fn ac09_wsl_server_tarballs_keep_the_newest_and_skip_folders_without_one() {
    let fx = Fixture::new("ext-tarballs");
    let tarball = "vscode-server-stable-linux-x64.tar.gz";
    for (commit, days) in [("aaa", 90), ("bbb", 2), ("ccc", 30)] {
        fx.file(&profile(&format!(r"vscode-remote-wsl\stable\{commit}\{tarball}")), 3000);
        set_age(&fx.path(&profile(&format!(r"vscode-remote-wsl\stable\{commit}"))), days);
    }
    fx.file(&profile(r"vscode-remote-wsl\stable\ddd\notes.txt"), 10);
    set_age(&fx.path(&profile(r"vscode-remote-wsl\stable\ddd")), 200);
    let report = fx.scan();
    let item = only(&report, ext::VSCODE_REMOTE_WSL_SERVER_TARBALLS);
    assert_eq!(
        entries_of(&fx, item),
        sorted(&[&profile(r"vscode-remote-wsl\stable\aaa"), &profile(r"vscode-remote-wsl\stable\ccc")])
    );
}

/// AC-09
#[test]
fn ac09_webview2_caches_skip_app_data_and_this_app() {
    let fx = Fixture::new("ext-webview");
    fx.file(&local(r"com.foo.app\EBWebView\Default\Cache\Cache_Data\x"), 700);
    fx.file(&local(r"com.foo.app\EBWebView\Default\GPUCache\x"), 300);
    fx.file(&local(r"com.foo.app\EBWebView\Default\Local Storage\leveldb\x"), 900);
    fx.file(&local(r"com.cleandev.app\EBWebView\Default\Cache\x"), 900);
    let report = fx.scan();
    let item = only(&report, ext::TAURI_WEBVIEW2_CACHES);
    assert_eq!(item.label.as_deref(), Some("com.foo.app"));
    assert_eq!(
        entries_of(&fx, item),
        sorted(&[&local(r"com.foo.app\EBWebView\Default\Cache"), &local(r"com.foo.app\EBWebView\Default\GPUCache")])
    );
}

/// AC-09
#[test]
fn ac09_squirrel_temp_and_crash_dumps_take_the_contents_and_keep_the_folder() {
    let fx = Fixture::new("ext-squirrel");
    fx.file(&local(r"SquirrelTemp\tempb\Update.exe"), 800);
    fx.file(&local(r"CrashDumps\app.exe.1234.dmp"), 800);
    fx.file(&local(r"SquirrelTempArchive\keep.bin"), 800);
    let report = fx.scan();
    let squirrel = only(&report, ext::SQUIRREL_TEMP);
    assert_eq!(squirrel.path, fx.path(&local("SquirrelTemp")).display().to_string());
    assert_eq!(entries_of(&fx, squirrel), vec![local(r"SquirrelTemp\tempb")]);
    let dumps = only(&report, ext::WINDOWS_CRASH_DUMPS);
    assert_eq!(entries_of(&fx, dumps), vec![local(r"CrashDumps\app.exe.1234.dmp")]);
}

/// AC-09
#[test]
fn ac09_codex_aux_takes_old_temp_and_logs_never_sessions_memories_databases_or_auth() {
    let fx = Fixture::new("ext-codex");
    let old = [r".codex\.tmp\run-1\out.txt", r".codex\log\codex-tui.log", r".codex\sandbox.2026-06-02.log", r".codex\.sandbox\sandbox.2026-06-03.log"];
    let kept = [r".codex\memories\note.md", r".codex\auth.json", r".codex\state_5.sqlite", r".codex\generated_images\a.png"];
    for rel in old.iter().chain(&kept) {
        fx.file(&profile(rel), 500);
    }
    fx.file(&profile(r".codex\log\fresh.log"), 500);
    age_tree(&fx.path(&profile(r".codex\.tmp")), 3);
    for rel in [r".codex\log\codex-tui.log", r".codex\sandbox.2026-06-02.log", r".codex\.sandbox\sandbox.2026-06-03.log"] {
        set_age(&fx.path(&profile(rel)), 3);
    }
    for rel in kept {
        set_age(&fx.path(&profile(rel)), 3);
    }
    let report = fx.scan();
    let item = only(&report, ext::CODEX_AUX);
    assert_eq!(
        entries_of(&fx, item),
        sorted(&[
            &profile(r".codex\.tmp\run-1"),
            &profile(r".codex\log\codex-tui.log"),
            &profile(r".codex\sandbox.2026-06-02.log"),
            &profile(r".codex\.sandbox\sandbox.2026-06-03.log"),
        ])
    );
}

/// AC-09, RULE-10
#[test]
fn ac09_package_caches_use_the_official_command_and_only_for_installed_tools() {
    let fx = Fixture::new("ext-packages");
    fx.file(&local(r"npm-cache\_cacache\index-v5\aa\bb"), 2000);
    fx.file(&local(r"npm-cache\_logs\debug.log"), 100);
    fx.file(&local(r"pip\Cache\http\x"), 1000);
    let report = fx.scan();
    let caches = by_rule(&report, ext::PACKAGE_MANAGER_CACHES);
    assert_eq!(caches.len(), 2);
    let npm = caches.iter().find(|c| c.label.as_deref() == Some("npm")).unwrap();
    assert_eq!(npm.via, Some("npm cache clean --force"));
    assert_eq!(npm.path, fx.path(&local(r"npm-cache\_cacache")).display().to_string());
    assert!(!npm.can_quarantine(), "a command item has no quarantine");
    let command = tool_command(npm.rule, &npm.path, npm.via).unwrap();
    assert_eq!((command.program.as_str(), command.args.join(" ").as_str()), ("npm", "cache clean --force"));
    assert!(tool_command(ext::PACKAGE_MANAGER_CACHES, &npm.path, Some("cmd /c rd /s /q C:\\")).is_none());

    let mut context = fx.context();
    context.locations.extended.has_tool = |tool| tool == "pip";
    let report = run_scan(&context, &mut SilentObserver);
    let caches = by_rule(&report, ext::PACKAGE_MANAGER_CACHES);
    assert_eq!(caches.iter().map(|c| c.label.clone().unwrap()).collect::<Vec<_>>(), vec!["pip"]);
}

/// AC-09
#[test]
fn ac09_dev_download_caches_take_only_the_known_cache_folders() {
    let fx = Fixture::new("ext-downloads");
    fx.file(&local(r"node-gyp\Cache\22.0.0\include\node.h"), 600);
    fx.file(&profile(r".pkg-cache\v3.5\fetched-v18"), 600);
    fx.file(&local(r"node-gyp\config\x"), 600);
    let report = fx.scan();
    let paths: Vec<String> = by_rule(&report, ext::DEV_DOWNLOAD_CACHES).iter().flat_map(|c| entries_of(&fx, c)).collect();
    assert_eq!(sorted(&paths.iter().map(String::as_str).collect::<Vec<_>>()), sorted(&[&local(r"node-gyp\Cache"), &profile(".pkg-cache")]));
}

/// AC-09
#[test]
fn ac09_cli_agent_old_versions_keep_the_active_one() {
    let fx = Fixture::new("ext-cli");
    fx.file(&local(r"cursor-agent\versions\2026.09.10-aaa\node.exe"), 900);
    fx.file(&local(r"cursor-agent\versions\2026.09.15-bbb\node.exe"), 900);
    let releases = r".codex\packages\app-server-daemon\releases";
    fx.file(&profile(&format!(r"{releases}\0.171.0-x86_64-pc-windows-msvc\codex.exe")), 900);
    fx.file(&profile(&format!(r"{releases}\0.172.0-x86_64-pc-windows-msvc\codex.exe")), 900);
    junction(
        &fx.path(&profile(r".codex\packages\app-server-daemon\current")),
        &fx.path(&profile(&format!(r"{releases}\0.172.0-x86_64-pc-windows-msvc"))),
    );
    fx.file(&profile(r".codex\packages\no-current\releases\1.0.0\x.exe"), 900);
    let report = fx.scan();
    let items = by_rule(&report, ext::CLI_AGENT_OLD_VERSIONS);
    assert_eq!(items.len(), 2, "cursor-agent and the codex package with a current link");
    let all: Vec<String> = items.iter().flat_map(|c| entries_of(&fx, c)).collect();
    assert_eq!(
        sorted(&all.iter().map(String::as_str).collect::<Vec<_>>()),
        sorted(&[&local(r"cursor-agent\versions\2026.09.10-aaa"), &profile(&format!(r"{releases}\0.171.0-x86_64-pc-windows-msvc"))])
    );
    assert!(items.iter().all(|c| c.category == Category::Uncertain && !c.is_recommended));
}

/// AC-09
#[test]
fn ac09_jetbrains_takes_system_dirs_of_versioned_products_only() {
    let fx = Fixture::new("ext-jetbrains");
    for sub in ["caches", "index", "log", "plugins"] {
        fx.file(&local(&format!(r"JetBrains\PhpStorm2025.1\{sub}\x")), 400);
    }
    fx.file(&local(r"JetBrains\Toolbox\caches\x"), 400);
    let report = fx.scan();
    let item = only(&report, ext::JETBRAINS_SYSTEM_DIRS);
    assert_eq!(item.label.as_deref(), Some("PhpStorm2025.1"));
    assert_eq!(
        entries_of(&fx, item),
        sorted(&[&local(r"JetBrains\PhpStorm2025.1\caches"), &local(r"JetBrains\PhpStorm2025.1\index"), &local(r"JetBrains\PhpStorm2025.1\log")])
    );
}

/// AC-09, RULE-14
#[test]
fn ac09_root_temp_dirs_go_to_quarantine_and_cannot_be_scan_roots() {
    let fx = Fixture::new("ext-roottemp");
    fx.file(r"tmp\script-out\a.json", 300);
    fx.file(r"tmpx\keep.txt", 300);
    let report = fx.scan();
    let item = only(&report, ext::USER_ROOT_TEMP_DIRS);
    assert_eq!(entries_of(&fx, item), vec![r"tmp\script-out".to_string()]);
    assert_eq!(item.category, Category::Uncertain);
    let (accepted, refused) = validate_roots(&[fx.path("tmp").display().to_string()], &fx.locations());
    assert!(accepted.is_empty() && refused.len() == 1, "C:\\tmp is a catalog location, not a root");
}

/// AC-09
#[test]
fn ac09_extension_old_versions_need_a_newer_one_and_must_be_unused() {
    assert_eq!(parse_extension_dir("anthropic.claude-code-2.1.300-win32-x64"), Some(("anthropic.claude-code".to_string(), vec![2, 1, 300])));
    assert_eq!(parse_extension_dir("extensions.json"), None);
    let names: Vec<String> = ["eamodio.gitlens-19.1.0", "eamodio.gitlens-19.3.0", "ms-python.python-2026.1.0", "a.b-1.0.0", "a.b-1.10.0"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(extension_old_versions(&names, &["a.b-1.0.0".to_string()]), vec!["eamodio.gitlens-19.1.0"]);

    let fx = Fixture::new("ext-extensions");
    for name in ["eamodio.gitlens-19.1.0", "eamodio.gitlens-19.3.0", "anthropic.claude-code-2.1.266-win32-x64", "anthropic.claude-code-2.1.300-win32-x64"] {
        fx.file(&profile(&format!(r".vscode\extensions\{name}\package.json")), 300);
    }
    fx.text(
        &profile(r".vscode\extensions\extensions.json"),
        r#"[{"relativeLocation":"eamodio.gitlens-19.3.0"},{"relativeLocation":"anthropic.claude-code-2.1.266-win32-x64"}]"#,
    );
    let report = fx.scan();
    let item = only(&report, ext::VSCODE_EXTENSION_OLD_VERSIONS);
    assert_eq!(entries_of(&fx, item), vec![profile(r".vscode\extensions\eamodio.gitlens-19.1.0")]);
}

/// AC-09
#[test]
fn ac09_huggingface_cache_takes_the_contents_of_the_hub_folder() {
    let fx = Fixture::new("ext-hf");
    fx.file(&profile(r".cache\huggingface\hub\models--org--m\blobs\abc"), 5000);
    fx.file(&profile(r".cache\other\x"), 5000);
    let report = fx.scan();
    let item = only(&report, ext::HUGGINGFACE_CACHE);
    assert_eq!(entries_of(&fx, item), vec![profile(r".cache\huggingface\hub")]);
    assert_eq!(item.category, Category::Uncertain);
}

/// Nenhuma regra nova aparece numa máquina sem esses locais.
#[test]
fn ac09_an_empty_profile_lists_no_extended_rule() {
    let fx = Fixture::new("ext-empty");
    let report = fx.scan();
    let extended: Vec<&str> = ext::EXTENDED_RULES.iter().map(|r| r.id).collect();
    let found: Vec<&PathBuf> = report.candidates.iter().filter(|c| extended.contains(&c.rule)).flat_map(|c| &c.entries).collect();
    assert!(found.is_empty(), "{found:?}");
}
