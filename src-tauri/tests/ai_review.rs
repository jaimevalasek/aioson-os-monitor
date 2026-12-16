//! CAP-ai-review: argv de cada CLI e pasta vazia (AC-16), payload só com metadados agrupado por
//! regra e projeto com limite por chamada (AC-14, BR-21), schema válido e inválido (AC-15),
//! promoção ignorada e rebaixamento aplicado (AC-18, AC-53), resposta com chamada de ferramenta
//! descartada (AC-16), falha, lentidão e fallback do provedor simulado (AC-17), resposta tardia que
//! não muda o modal (AC-53) e os tokens no log (AC-33).
mod common;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aioson_os_monitor_lib::ai::payload::{self, MAX_ITEMS_PER_CALL, RESPONSE_SCHEMA};
use aioson_os_monitor_lib::ai::provider::{self, AiRunner, Invocation, ProviderFailure};
use aioson_os_monitor_lib::ai::response::{self, ResponseError};
use aioson_os_monitor_lib::ai::service as ai_service;
use aioson_os_monitor_lib::ai::selection::{Selection, Target};
use aioson_os_monitor_lib::ai::{AiReviewState, AiStatus, Recommendation, ReviewOutcome, ReviewRequest, Risk, run_review};
use aioson_os_monitor_lib::app_state::AppState;
use aioson_os_monitor_lib::batch::{BatchProposal, ItemAction};
use aioson_os_monitor_lib::history::{self, AUDIT_FILE, AuditEvent};
use aioson_os_monitor_lib::i18n::{self, Catalog};
use aioson_os_monitor_lib::scan::catalog::{self, Category};
use aioson_os_monitor_lib::scan::walker::Measure;
use aioson_os_monitor_lib::scan::{Candidate, ScanReport, apply_protection};
use aioson_os_monitor_lib::settings::{AiProvider, LoadedSettings, Settings};
use common::{Fixture, age_tree, at, commit_repo};

const SECRET: &str = "SECRET-CONTENT-7f3a9c-never-leaves";

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64
}

/// Máquina de fixture: projeto Rust inativo com `target` (um arquivo com conteúdo secreto), projeto
/// web inativo com `node_modules`, sessões antigas do Codex (incerto) e `release-artifacts` (protegido).
fn machine(fx: &Fixture) -> ScanReport {
    let rust = fx.path(r"dev\engine");
    fx.text(r"dev\engine\Cargo.toml", "[package]");
    fx.text(r"dev\engine\src\main.rs", "fn main() {}");
    fx.text(r"dev\engine\target\CACHEDIR.TAG", "Signature: 8a477f597d28d172789f06886806bc55");
    fx.text(r"dev\engine\target\debug\notes.txt", SECRET);
    fx.file(r"dev\engine\target\debug\app.exe", 4000);
    age_tree(&rust.join("src"), 40);
    age_tree(&rust.join("Cargo.toml"), 40);

    let web = fx.path(r"dev\web");
    fx.text(r"dev\web\package.json", "{}");
    fx.text(r"dev\web\src\index.ts", "export {};");
    fx.file(r"dev\web\node_modules\a\index.js", 3000);
    fx.file(r"dev\web\release-artifacts\setup-1.0.exe", 2000);
    commit_repo(&web, 40);
    age_tree(&web.join("node_modules"), 40);
    age_tree(&web.join("src"), 40);
    age_tree(&web.join("package.json"), 40);

    fx.file(r"Users\dev\.codex\sessions\2026\08\01\rollout-a.jsonl", 900);
    age_tree(&fx.path(r"Users\dev\.codex\sessions\2026\08"), 60);
    fx.scan()
}

fn find<'a>(report: &'a ScanReport, rule: &str) -> &'a Candidate {
    report.candidates.iter().find(|c| c.rule == rule).unwrap_or_else(|| panic!("no {rule} candidate"))
}

/// Resposta do provedor simulado.
#[derive(Clone)]
enum Reply {
    Stdout(String),
    Fail(ProviderFailure),
    /// Responde depois de `Duration`, se o prazo deixar.
    Slow(Duration, String),
}

/// Provedor simulado: uma resposta por provedor, e o registro das chamadas.
struct FakeRunner {
    replies: Vec<(AiProvider, Reply)>,
    calls: RefCell<Vec<(AiProvider, String)>>,
    targets: RefCell<Vec<Target>>,
    deadlines: RefCell<Vec<Instant>>,
}

impl FakeRunner {
    fn new(replies: &[(AiProvider, Reply)]) -> Self {
        Self { replies: replies.to_vec(), calls: RefCell::default(), targets: RefCell::default(), deadlines: RefCell::default() }
    }

    fn providers(&self) -> Vec<AiProvider> {
        self.calls.borrow().iter().map(|(p, _)| *p).collect()
    }
}

impl AiRunner for FakeRunner {
    fn run(&self, target: &Target, prompt: &str, deadline: Instant, _cancel: &AtomicBool) -> Result<String, ProviderFailure> {
        self.targets.borrow_mut().push(target.clone());
        self.deadlines.borrow_mut().push(deadline);
        let provider = target.provider;
        self.calls.borrow_mut().push((provider, prompt.to_string()));
        let reply = self.replies.iter().find(|(p, _)| *p == provider).map(|(_, reply)| reply.clone());
        match reply {
            None => Err(ProviderFailure::NotInstalled),
            Some(Reply::Stdout(out)) => Ok(out),
            Some(Reply::Fail(failure)) => Err(failure),
            Some(Reply::Slow(delay, out)) => {
                let ready = Instant::now() + delay;
                if ready > deadline {
                    thread::sleep(deadline.saturating_duration_since(Instant::now()));
                    return Err(ProviderFailure::TimedOut);
                }
                thread::sleep(delay);
                Ok(out)
            }
        }
    }
}

/// Saída de `claude -p --output-format json --json-schema` com `structured_output`.
fn claude_stdout(reviews: serde_json::Value) -> String {
    serde_json::json!({
        "type": "result",
        "subtype": "success",
        "is_error": false,
        "num_turns": 2,
        "result": reviews.to_string(),
        "structured_output": reviews,
        "permission_denials": [],
        "total_cost_usd": 0.0123,
        "usage": {
            "input_tokens": 12,
            "cache_creation_input_tokens": 3100,
            "cache_read_input_tokens": 40,
            "output_tokens": 580,
            "server_tool_use": { "web_search_requests": 0, "web_fetch_requests": 0 }
        },
        "subagent_stats": { "spawned": 0 }
    })
    .to_string()
}

/// Saída JSONL de `codex exec --json` com a mensagem final.
fn codex_stdout(reviews: serde_json::Value) -> String {
    [
        serde_json::json!({ "type": "thread.started", "thread_id": "t1" }),
        serde_json::json!({ "type": "turn.started" }),
        serde_json::json!({ "type": "item.completed", "item": { "id": "item_0", "type": "agent_message", "text": reviews.to_string() } }),
        serde_json::json!({ "type": "turn.completed", "usage": { "input_tokens": 11671, "cached_input_tokens": 0, "output_tokens": 111 } }),
    ]
    .iter()
    .map(|event| event.to_string())
    .collect::<Vec<_>>()
    .join("\n")
}

fn entry(target: &str, risk: &str, recommendation: &str) -> serde_json::Value {
    serde_json::json!({
        "target": target,
        "risk": risk,
        "explanation": format!("Explicação da IA para {target}."),
        "regenerable": true,
        "regenCost": "Um build de alguns minutos.",
        "recommendation": recommendation,
    })
}

/// Id do grupo de um candidato no payload que a revisão vai montar.
fn group_of(report: &ScanReport, candidate_id: &str) -> String {
    let built = payload::build(&report.candidates, now_ms());
    built
        .group_ids
        .iter()
        .find(|(_, ids)| ids.iter().any(|id| id == candidate_id))
        .map(|(group, _)| group.clone())
        .unwrap_or_else(|| panic!("{candidate_id} is not in the payload"))
}

fn request(report: &ScanReport, provider: AiProvider, fallback: bool, timeout: Duration) -> ReviewRequest<'_> {
    ReviewRequest { candidates: &report.candidates, selection: Selection::new(provider, fallback, timeout, &Default::default(), &Default::default()), now_ms: now_ms() }
}

/// Aplica a revisão como o app faz (`AppState::apply_ai_review`), sobre uma cópia do relatório.
fn applied(report: &ScanReport, outcome: &ReviewOutcome) -> ScanReport {
    let mut next = report.clone();
    next.ai = outcome.state.clone();
    for candidate in &mut next.candidates {
        candidate.review = outcome.reviews.get(&candidate.id).cloned();
    }
    apply_protection(&mut next.candidates, &[]);
    next
}

// ---------------------------------------------------------------- AC-16: linha de comando

#[test]
fn ac16_claude_argv_is_headless_without_session_tools_hooks_or_mcp() {
    let args = provider::claude_args(RESPONSE_SCHEMA);
    let has_pair = |flag: &str, value: &str| args.windows(2).any(|w| w[0] == flag && w[1] == value);
    assert_eq!(args[0], "-p");
    assert!(args.contains(&"--no-session-persistence".to_string()));
    assert!(has_pair("--output-format", "json"));
    assert!(has_pair("--json-schema", RESPONSE_SCHEMA));
    // Nenhuma ferramenta embutida, MCP só do --mcp-config (nenhum) e modo seguro (sem hooks nem plugins).
    assert!(has_pair("--tools", ""));
    assert!(args.contains(&"--strict-mcp-config".to_string()));
    assert!(!args.contains(&"--mcp-config".to_string()));
    assert!(args.contains(&"--safe-mode".to_string()));
    assert!(has_pair("--settings", r#"{"disableAllHooks":true}"#));
    // O prompt nunca vai na linha de comando: vai pela entrada padrão.
    assert!(!args.iter().any(|arg| arg.contains("Grupos")));
}

#[test]
fn ac16_codex_argv_is_ephemeral_read_only_with_schema_and_tools_off() {
    let schema = PathBuf::from(r"C:\tmp\aioson-os-monitor-ai-1\schema.json");
    let work = PathBuf::from(r"C:\tmp\aioson-os-monitor-ai-1\work");
    let args = provider::codex_args(&schema, &work);
    let has_pair = |flag: &str, value: &str| args.windows(2).any(|w| w[0] == flag && w[1] == value);
    assert_eq!(args[0], "exec");
    assert!(args.contains(&"--ephemeral".to_string()));
    assert!(has_pair("--sandbox", "read-only"));
    assert!(has_pair("--output-schema", &schema.display().to_string()));
    assert!(has_pair("-C", &work.display().to_string()));
    // Sem a configuração do usuário (servidores MCP), sem regras dele e sem ferramentas.
    assert!(args.contains(&"--ignore-user-config".to_string()));
    for feature in ["shell_tool", "unified_exec", "hooks", "plugins", "apps"] {
        assert!(has_pair("--disable", feature), "--disable {feature} missing");
    }
    assert!(has_pair("-c", r#"web_search="disabled""#));
    assert_eq!(args.last().map(String::as_str), Some("-"), "prompt comes from stdin");
}

#[test]
fn ac16_each_call_runs_in_an_empty_work_dir_with_the_schema_outside_it() {
    let fx = Fixture::new("ai-prepare");
    let base = fx.dir("tmp");
    let codex = provider::prepare(AiProvider::Codex, PathBuf::from("codex.exe"), &base).unwrap();
    assert!(codex.workdir.is_dir());
    assert_eq!(fs::read_dir(&codex.workdir).unwrap().count(), 0, "work dir must be empty");
    let schema = codex.args.windows(2).find(|w| w[0] == "--output-schema").map(|w| PathBuf::from(&w[1])).unwrap();
    assert!(!schema.starts_with(&codex.workdir));
    assert_eq!(fs::read_to_string(&schema).unwrap(), RESPONSE_SCHEMA);

    let claude = provider::prepare(AiProvider::Claude, PathBuf::from("claude.exe"), &base).unwrap();
    assert_ne!(claude.workdir, codex.workdir, "each call gets its own folder");
    assert_eq!(fs::read_dir(&claude.workdir).unwrap().count(), 0);
}

#[test]
fn ac16_the_real_executable_is_used_never_the_cmd_shim() {
    let fx = Fixture::new("ai-exe");
    let npm = fx.dir("nodejs");
    fx.text(r"nodejs\claude.cmd", "@ECHO off");
    let claude_exe = fx.file(r"nodejs\node_modules\@anthropic-ai\claude-code\bin\claude.exe", 10);
    fx.text(r"nodejs\codex.cmd", "@ECHO off");
    let codex_exe = fx.file(
        r"nodejs\node_modules\@openai\codex\node_modules\@openai\codex-win32-x64\vendor\x86_64-pc-windows-msvc\bin\codex.exe",
        10,
    );
    let dirs = vec![fx.dir("empty"), npm.clone()];
    assert_eq!(provider::find_executable(AiProvider::Claude, &dirs, None), Some(claude_exe));
    assert_eq!(provider::find_executable(AiProvider::Codex, &dirs, None), Some(codex_exe));

    // Um executável direto no PATH vem antes do atalho.
    let direct = fx.file(r"bin\codex.exe", 10);
    let dirs = vec![fx.path("bin"), npm];
    assert_eq!(provider::find_executable(AiProvider::Codex, &dirs, None), Some(direct));
    assert_eq!(provider::find_executable(AiProvider::None, &dirs, None), None);
    // Sem nada instalado: nenhum executável (o provedor vira "não está instalado").
    assert_eq!(provider::find_executable(AiProvider::Claude, &[fx.path("empty")], Some(&fx.path("home"))), None);
}

#[test]
fn ac16_settings_screen_shows_the_real_argv() {
    let calls = Selection::new(AiProvider::Claude, true, Duration::ZERO, &Default::default(), &Default::default()).preview();
    assert!(calls[0].command.as_deref().unwrap().starts_with("claude -p --no-session-persistence --output-format json --json-schema <schema>"));
    assert!(calls[1].command.as_deref().unwrap().starts_with("codex exec --ephemeral --sandbox read-only --output-schema schema.json"));
    assert_eq!(provider::display_call(AiProvider::None), "(nenhuma chamada)");
}

// ---------------------------------------------------------------- AC-14: payload

#[test]
fn ac14_payload_has_only_metadata_grouped_by_rule_and_project_and_no_file_content() {
    let fx = Fixture::new("ai-payload");
    let report = machine(&fx);
    let now = now_ms();
    let built = payload::build(&report.candidates, now);
    let prompt = payload::prompt(&built, now);

    assert!(!prompt.contains(SECRET), "file content must never leave the machine");
    let target = find(&report, catalog::CARGO_TARGET);
    let node = find(&report, catalog::NODE_MODULES);
    assert!(prompt.contains(&serde_json::to_string(&target.path).unwrap()), "the path is sent");
    let protected = find(&report, catalog::RELEASE_ARTIFACTS);
    assert!(!prompt.contains(&serde_json::to_string(&protected.path).unwrap()), "protected items are never sent");

    let group = built.groups.iter().find(|g| g.rule == catalog::NODE_MODULES).unwrap();
    let project = node.project.as_ref().unwrap();
    assert_eq!(group.project.as_deref(), Some(project.root.as_str()));
    assert_eq!(group.last_commit, project.last_commit_ms.map(payload::date_text));
    assert_eq!(group.items.len(), 1);
    let item = serde_json::to_value(&group.items[0]).unwrap();
    let keys: Vec<&str> = item.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, vec!["ageDays", "id", "path", "sizeBytes"]);
    assert_eq!(item["sizeBytes"], node.size_bytes);
    assert!(item["ageDays"].as_i64().unwrap() >= 39);
    assert_eq!(built.sent_count, 3, "target, node_modules and codex sessions");
    assert_eq!(built.not_sent_count, 0);
}

#[test]
fn ac14_one_call_per_analysis_carries_every_group() {
    let fx = Fixture::new("ai-one-call");
    let report = machine(&fx);
    let reviews = serde_json::json!({ "reviews": [entry("g1", "low", "delete")] });
    let runner = FakeRunner::new(&[(AiProvider::Claude, Reply::Stdout(claude_stdout(reviews)))]);
    run_review(&request(&report, AiProvider::Claude, true, Duration::from_secs(120)), &runner, &AtomicBool::new(false));
    let calls = runner.calls.borrow();
    assert_eq!(calls.len(), 1);
    for rule in [catalog::CARGO_TARGET, catalog::NODE_MODULES, catalog::CODEX_SESSIONS] {
        assert!(calls[0].1.contains(&format!("\"rule\":\"{rule}\"")), "{rule} group missing from the single call");
    }
}

fn synthetic(rule: &'static str, index: usize, bytes: u64) -> Candidate {
    let path = PathBuf::from(format!(r"C:\dev\p{index}\node_modules"));
    Candidate::new(rule, &path, vec![path.clone()], &Measure { bytes, ..Measure::default() })
}

#[test]
fn br21_groups_over_the_per_call_limit_keep_the_rule_text_and_are_counted() {
    let extra = 25;
    let mut candidates: Vec<Candidate> =
        (0..MAX_ITEMS_PER_CALL + extra).map(|i| synthetic(catalog::NODE_MODULES, i, 10_000 + i as u64)).collect();
    apply_protection(&mut candidates, &[]);
    let built = payload::build(&candidates, now_ms());
    assert_eq!(built.sent_count, MAX_ITEMS_PER_CALL);
    assert_eq!(built.not_sent_count, extra);
    // Os maiores vão primeiro.
    let smallest = candidates.iter().min_by_key(|c| c.size_bytes).unwrap();
    assert!(!built.item_ids.values().any(|id| id == &smallest.id));

    let reviews: Vec<serde_json::Value> = built.groups.iter().map(|g| entry(&g.id, "low", "delete")).collect();
    let runner = FakeRunner::new(&[(AiProvider::Claude, Reply::Stdout(claude_stdout(serde_json::json!({ "reviews": reviews }))))]);
    let request = ReviewRequest { candidates: &candidates, selection: Selection::new(AiProvider::Claude, false, Duration::from_secs(120), &Default::default(), &Default::default()), now_ms: now_ms() };
    let outcome = run_review(&request, &runner, &AtomicBool::new(false));
    assert_eq!(outcome.state.status, AiStatus::Done);
    assert_eq!(outcome.state.not_sent_count, extra);
    assert_eq!(outcome.reviews.len(), MAX_ITEMS_PER_CALL);
    assert!(!outcome.reviews.contains_key(&smallest.id), "an item left out keeps the rule text");
}

// ---------------------------------------------------------------- AC-15: schema

#[test]
fn ac15_valid_response_gives_each_item_risk_explanation_cost_and_recommendation() {
    let fx = Fixture::new("ai-valid");
    let report = machine(&fx);
    let target = find(&report, catalog::CARGO_TARGET);
    let group = group_of(&report, &target.id);
    let reviews = serde_json::json!({ "reviews": [entry(&group, "medium", "delete")] });
    let runner = FakeRunner::new(&[(AiProvider::Claude, Reply::Stdout(claude_stdout(reviews)))]);
    let outcome = run_review(&request(&report, AiProvider::Claude, true, Duration::from_secs(120)), &runner, &AtomicBool::new(false));

    assert_eq!(outcome.state.status, AiStatus::Done);
    assert_eq!(outcome.state.provider, Some(AiProvider::Claude));
    let review = outcome.reviews.get(&target.id).expect("target reviewed");
    assert_eq!(review.risk, Risk::Medium);
    assert_eq!(review.explanation, format!("Explicação da IA para {group}."));
    assert_eq!(review.regen_cost, "Um build de alguns minutos.");
    assert!(review.regenerable);
    assert_eq!(review.applied, Recommendation::Delete);
    // Itens sem entrada válida ficam com o texto fixo da regra.
    assert!(!outcome.reviews.contains_key(&find(&report, catalog::NODE_MODULES).id));
}

#[test]
fn ac15_entries_outside_the_schema_are_dropped_and_keep_the_rule_text() {
    let fx = Fixture::new("ai-invalid-entries");
    let report = machine(&fx);
    let target = find(&report, catalog::CARGO_TARGET);
    let node = find(&report, catalog::NODE_MODULES);
    let sessions = find(&report, catalog::CODEX_SESSIONS);
    let mut wrong_enum = entry(&group_of(&report, &node.id), "catastrophic", "delete");
    wrong_enum["risk"] = serde_json::json!("catastrophic");
    let mut missing = entry(&group_of(&report, &sessions.id), "low", "keep");
    missing.as_object_mut().unwrap().remove("regenCost");
    let reviews = serde_json::json!({ "reviews": [entry(&group_of(&report, &target.id), "low", "delete"), wrong_enum, missing] });
    let entries = response::validate(&reviews).unwrap();
    assert_eq!(entries.len(), 1);

    let runner = FakeRunner::new(&[(AiProvider::Claude, Reply::Stdout(claude_stdout(reviews)))]);
    let outcome = run_review(&request(&report, AiProvider::Claude, false, Duration::from_secs(120)), &runner, &AtomicBool::new(false));
    assert_eq!(outcome.state.status, AiStatus::Done);
    assert!(outcome.reviews.contains_key(&target.id));
    assert!(!outcome.reviews.contains_key(&node.id));
    assert!(!outcome.reviews.contains_key(&sessions.id));
}

#[test]
fn ac15_a_response_with_no_valid_entry_is_invalid_and_the_list_keeps_the_rules() {
    let invalid = [
        serde_json::json!([]),
        serde_json::json!({ "items": [] }),
        serde_json::json!({ "reviews": [entry("g1", "low", "delete")], "extra": 1 }),
        serde_json::json!({ "reviews": [{ "target": "g1", "risk": "low" }] }),
        serde_json::json!({ "reviews": [{ "target": "g1", "risk": "low", "explanation": " ", "regenerable": true, "regenCost": "x", "recommendation": "delete" }] }),
    ];
    for structured in &invalid {
        assert!(matches!(response::validate(structured), Err(ResponseError::Schema(_))), "{structured} accepted");
    }

    let fx = Fixture::new("ai-invalid");
    let report = machine(&fx);
    let runner = FakeRunner::new(&[(AiProvider::Claude, Reply::Stdout(claude_stdout(serde_json::json!({ "reviews": [] }))))]);
    let outcome = run_review(&request(&report, AiProvider::Claude, false, Duration::from_secs(120)), &runner, &AtomicBool::new(false));
    assert_eq!(outcome.state.status, AiStatus::Unavailable);
    assert!(outcome.reviews.is_empty());
    assert_eq!(outcome.state.reason.as_deref(), Some("A resposta do Claude Code não passou no schema."));
}

// ---------------------------------------------------------------- AC-18 / AC-53: RULE-02

#[test]
fn ac18_promoting_an_uncertain_item_to_delete_is_ignored() {
    let fx = Fixture::new("ai-promote");
    let report = machine(&fx);
    let sessions = find(&report, catalog::CODEX_SESSIONS);
    assert_eq!(sessions.category, Category::Uncertain);
    let reviews = serde_json::json!({ "reviews": [entry(&group_of(&report, &sessions.id), "low", "delete")] });
    let runner = FakeRunner::new(&[(AiProvider::Claude, Reply::Stdout(claude_stdout(reviews)))]);
    let outcome = run_review(&request(&report, AiProvider::Claude, false, Duration::from_secs(120)), &runner, &AtomicBool::new(false));
    let review = &outcome.reviews[&sessions.id];
    assert_eq!(review.suggested, Recommendation::Delete);
    assert_eq!(review.applied, Recommendation::Quarantine);

    let after = applied(&report, &outcome);
    let item = at(&after, Path::new(&sessions.path)).unwrap();
    assert_eq!(item.category, Category::Uncertain);
    let proposal = BatchProposal::from_report(&after, std::slice::from_ref(&item.id), fx.quarantine_target()).unwrap();
    assert_eq!(proposal.view().items[0].action, ItemAction::Quarantine, "never deleted for good");
}

#[test]
fn ac18_protected_items_never_get_a_review() {
    let fx = Fixture::new("ai-protected");
    let report = machine(&fx);
    let protected = find(&report, catalog::RELEASE_ARTIFACTS);
    // Um alvo forjado com o id interno do candidato protegido não liga a nada.
    let reviews = serde_json::json!({ "reviews": [entry(&protected.id, "low", "delete"), entry("g1", "low", "delete")] });
    let runner = FakeRunner::new(&[(AiProvider::Claude, Reply::Stdout(claude_stdout(reviews)))]);
    let outcome = run_review(&request(&report, AiProvider::Claude, false, Duration::from_secs(120)), &runner, &AtomicBool::new(false));
    assert!(!outcome.reviews.contains_key(&protected.id));
    let after = applied(&report, &outcome);
    assert_eq!(at(&after, Path::new(&protected.path)).unwrap().category, Category::Protected);
}

#[test]
fn ac53_demoting_delete_to_quarantine_changes_the_destination_in_the_batch() {
    let fx = Fixture::new("ai-demote");
    let report = machine(&fx);
    let target = find(&report, catalog::CARGO_TARGET);
    assert!(target.is_recommended);
    let reviews = serde_json::json!({ "reviews": [entry(&group_of(&report, &target.id), "medium", "quarantine")] });
    let runner = FakeRunner::new(&[(AiProvider::Claude, Reply::Stdout(claude_stdout(reviews)))]);
    let outcome = run_review(&request(&report, AiProvider::Claude, false, Duration::from_secs(120)), &runner, &AtomicBool::new(false));
    let after = applied(&report, &outcome);
    let item = at(&after, Path::new(&target.path)).unwrap();
    assert_eq!(item.category, Category::Uncertain, "the item moves to quarantine");
    assert_eq!(item.rule_category, Category::Regenerable);
    assert!(item.is_demoted_by_ai());

    let proposal = BatchProposal::from_report(&after, std::slice::from_ref(&item.id), fx.quarantine_target()).unwrap();
    let view = proposal.view();
    assert_eq!(view.items[0].action, ItemAction::Quarantine);
    assert!(view.items[0].demoted_by_ai);
    assert_eq!(view.quarantine_count, 1);
    assert_eq!(view.delete_count, 0);
}

#[test]
fn ac53_keep_unselects_the_item_which_stays_selectable() {
    let fx = Fixture::new("ai-keep");
    let report = machine(&fx);
    let node = find(&report, catalog::NODE_MODULES);
    assert!(node.is_recommended);
    let reviews = serde_json::json!({ "reviews": [entry(&group_of(&report, &node.id), "high", "keep")] });
    let runner = FakeRunner::new(&[(AiProvider::Claude, Reply::Stdout(claude_stdout(reviews)))]);
    let outcome = run_review(&request(&report, AiProvider::Claude, false, Duration::from_secs(120)), &runner, &AtomicBool::new(false));
    let after = applied(&report, &outcome);
    let item = at(&after, Path::new(&node.path)).unwrap();
    assert!(!item.is_recommended, "keep leaves the pre-selection");
    assert_eq!(item.category, Category::Regenerable, "still selectable, with the AI warning");
    assert!(item.is_kept_by_ai());
    // Marcado pelo usuário mesmo assim, o item entra no lote com o destino da regra.
    let proposal = BatchProposal::from_report(&after, std::slice::from_ref(&item.id), fx.quarantine_target()).unwrap();
    assert_eq!(proposal.view().items[0].action, ItemAction::Delete);
}

#[test]
fn ac53_items_cleaned_by_command_have_no_quarantine_so_demotion_means_keep() {
    let mut store = synthetic(catalog::PNPM_STORE, 1, 5000);
    store.via = Some("pnpm store prune");
    let mut candidates = vec![store];
    apply_protection(&mut candidates, &[]);
    let built = payload::build(&candidates, now_ms());
    let reviews = serde_json::json!({ "reviews": [entry(&built.groups[0].id, "low", "quarantine")] });
    let runner = FakeRunner::new(&[(AiProvider::Claude, Reply::Stdout(claude_stdout(reviews)))]);
    let request = ReviewRequest { candidates: &candidates, selection: Selection::new(AiProvider::Claude, false, Duration::from_secs(60), &Default::default(), &Default::default()), now_ms: now_ms() };
    let outcome = run_review(&request, &runner, &AtomicBool::new(false));
    assert_eq!(outcome.reviews[&candidates[0].id].applied, Recommendation::Keep);
}

#[test]
fn ac53_late_response_updates_only_the_list_never_the_open_modal() {
    let fx = Fixture::new("ai-late");
    let report = machine(&fx);
    let target = find(&report, catalog::CARGO_TARGET).clone();
    let started_at = report.started_at_ms;
    let state = AppState::new(fx.path("appdata"), LoadedSettings { settings: Settings::default(), warning: None });
    let mut pending = report.clone();
    pending.ai = AiReviewState::pending(AiProvider::Claude);
    state.finish_scan(pending);

    // O usuário marcou o target e abriu o modal antes da resposta.
    let shown = state.report_by_started_at(started_at).unwrap();
    let proposal = BatchProposal::from_report(&shown, std::slice::from_ref(&target.id), fx.quarantine_target()).unwrap();
    state.set_proposal(proposal);

    let reviews = serde_json::json!({ "reviews": [entry(&group_of(&report, &target.id), "medium", "quarantine")] });
    let runner = FakeRunner::new(&[(AiProvider::Claude, Reply::Stdout(claude_stdout(reviews)))]);
    let outcome = run_review(&request(&report, AiProvider::Claude, false, Duration::from_secs(120)), &runner, &AtomicBool::new(false));
    let updated = state.apply_ai_review(started_at, outcome.state, &outcome.reviews).unwrap();

    let listed = at(&updated, Path::new(&target.path)).unwrap();
    assert_eq!(listed.category, Category::Uncertain, "the list shows the new destination");
    assert_eq!(updated.ai.status, AiStatus::Done);
    let open = state.take_proposal().unwrap();
    assert_eq!(open.view().items[0].action, ItemAction::Delete, "the open modal keeps what it showed");
}

// ---------------------------------------------------------------- AC-16: chamada de ferramenta

#[test]
fn ac16_claude_response_that_used_a_tool_is_discarded() {
    let reviews = serde_json::json!({ "reviews": [entry("g1", "low", "delete")] });
    let mut denied: serde_json::Value = serde_json::from_str(&claude_stdout(reviews.clone())).unwrap();
    denied["permission_denials"] = serde_json::json!([{ "tool_name": "Read", "tool_input": { "file_path": "C:\\dev\\x" } }]);
    assert_eq!(response::parse_claude(&denied.to_string()), Err(ResponseError::ToolCall(1)));

    let mut searched: serde_json::Value = serde_json::from_str(&claude_stdout(reviews.clone())).unwrap();
    searched["usage"]["server_tool_use"]["web_fetch_requests"] = serde_json::json!(2);
    assert_eq!(response::parse_claude(&searched.to_string()), Err(ResponseError::ToolCall(2)));

    let clean = response::parse_claude(&claude_stdout(reviews)).unwrap();
    assert_eq!(clean.usage.input_tokens, 3112);
    assert_eq!(clean.usage.cached_input_tokens, 40);
    assert_eq!(clean.usage.output_tokens, 580);
    assert_eq!(clean.usage.cost_usd, Some(0.0123));
}

#[test]
fn ac16_codex_response_with_a_command_execution_is_discarded_and_the_fallback_runs() {
    let fx = Fixture::new("ai-codex-tool");
    let report = machine(&fx);
    let reviews = serde_json::json!({ "reviews": [entry("g1", "low", "delete")] });
    let mut events: Vec<String> = codex_stdout(reviews.clone()).lines().map(str::to_string).collect();
    events.insert(
        2,
        serde_json::json!({ "type": "item.completed", "item": { "id": "item_9", "type": "command_execution", "command": "type C:\\dev\\x" } })
            .to_string(),
    );
    let with_tool = events.join("\n");
    assert_eq!(response::parse_codex(&with_tool), Err(ResponseError::ToolCall(1)));

    let runner = FakeRunner::new(&[
        (AiProvider::Codex, Reply::Stdout(with_tool)),
        (AiProvider::Claude, Reply::Stdout(claude_stdout(reviews))),
    ]);
    let outcome = run_review(&request(&report, AiProvider::Codex, true, Duration::from_secs(120)), &runner, &AtomicBool::new(false));
    assert_eq!(runner.providers(), vec![AiProvider::Codex, AiProvider::Claude]);
    assert_eq!(outcome.state.provider, Some(AiProvider::Claude));
    assert_eq!(outcome.attempts[0].tool_calls, 1);
    assert!(outcome.attempts[0].failure.as_deref().unwrap().contains("chamada de ferramenta"));
}

#[test]
fn ac15_codex_jsonl_gives_the_final_message_and_the_tokens() {
    let reviews = serde_json::json!({ "reviews": [entry("g1", "low", "delete")] });
    let parsed = response::parse_codex(&codex_stdout(reviews.clone())).unwrap();
    assert_eq!(parsed.structured, reviews);
    assert_eq!(parsed.usage.input_tokens, 11671);
    assert_eq!(parsed.usage.output_tokens, 111);
    let failed = r#"{"type":"turn.failed","error":{"message":"Not logged in"}}"#;
    assert_eq!(response::parse_codex(failed), Err(ResponseError::Cli("Not logged in".to_string())));
}

// ---------------------------------------------------------------- AC-17: falha, lentidão, fallback

#[test]
fn ac17_failed_provider_falls_back_to_the_other_when_enabled() {
    let fx = Fixture::new("ai-fallback");
    let report = machine(&fx);
    let reviews = serde_json::json!({ "reviews": [entry("g1", "low", "delete")] });
    let runner = FakeRunner::new(&[
        (AiProvider::Claude, Reply::Fail(ProviderFailure::Failed("not logged in".into()))),
        (AiProvider::Codex, Reply::Stdout(codex_stdout(reviews))),
    ]);
    let outcome = run_review(&request(&report, AiProvider::Claude, true, Duration::from_secs(120)), &runner, &AtomicBool::new(false));
    assert_eq!(runner.providers(), vec![AiProvider::Claude, AiProvider::Codex]);
    assert_eq!(outcome.state.status, AiStatus::Done);
    assert_eq!(outcome.state.provider, Some(AiProvider::Codex));
    assert!(outcome.reviews.values().all(|review| review.provider == AiProvider::Codex));
    assert_eq!(outcome.state.reason.as_deref(), Some("O Claude Code falhou (sem login)."));
}

// ---------------------------------------------------------------- app-i18n: idioma da saída da IA

/// AC-app-i18n-07: a explicação e o custo de regenerar são pedidos no idioma em uso, nomeado pelo
/// nome e pela etiqueta do arquivo; as regras enviadas vão no mesmo idioma.
#[test]
fn ac_app_i18n_07_the_prompt_asks_for_explanation_and_regen_cost_in_the_active_language() {
    let fx = Fixture::new("ai-language");
    let report = machine(&fx);
    let now = now_ms();
    let built = payload::build(&report.candidates, now);

    let english = i18n::with_language("en", || payload::prompt(&built, now));
    assert!(english.contains("- explanation: no idioma English (en), até 200 caracteres"), "{english}");
    assert!(english.contains("- regenCost: no idioma English (en), até 120 caracteres"), "{english}");
    assert!(!english.contains("português do Brasil"));
    assert!(english.contains("target folder with CACHEDIR.TAG and Cargo.toml in the parent"), "rule texts go in English");

    let portuguese = i18n::with_language("pt-BR", || payload::prompt(&built, now));
    assert!(portuguese.contains("- explanation: no idioma Português (Brasil) (pt-BR), até 200 caracteres"));
    assert!(portuguese.contains("- regenCost: no idioma Português (Brasil) (pt-BR), até 120 caracteres"));
    assert!(portuguese.contains("Pasta target com CACHEDIR.TAG e Cargo.toml no pai"));
}

/// AC-app-i18n-07: um idioma acrescentado depois é nomeado pelo próprio arquivo, sem código.
#[test]
fn ac_app_i18n_07_a_language_added_later_is_named_by_its_file() {
    let catalog = Catalog::from_sources(&[("es", r#"{ "_meta": { "name": "Español" } }"#)]);
    assert_eq!(catalog.language_label("es"), "Español (es)");
    assert_eq!(i18n::with_language("en", i18n::output_language), "English (en)");
    assert_eq!(i18n::with_language("pt-BR", i18n::output_language), "Português (Brasil) (pt-BR)");
}

/// AC-app-i18n-06: o aviso "Revisão por IA indisponível" sai no idioma em uso; o nome do
/// provedor fica igual (AC-app-i18n-15).
#[test]
fn ac_app_i18n_06_the_unavailable_reason_follows_the_language() {
    let fx = Fixture::new("ai-unavailable-en");
    let report = machine(&fx);
    let runner = FakeRunner::new(&[]);
    let outcome = i18n::with_language("en", || {
        run_review(&request(&report, AiProvider::Claude, true, Duration::from_secs(120)), &runner, &AtomicBool::new(false))
    });
    assert_eq!(outcome.state.reason.as_deref(), Some("Claude Code is not installed and Codex is not installed."));
}

#[test]
fn ac17_without_fallback_a_failure_makes_the_review_unavailable() {
    let fx = Fixture::new("ai-no-fallback");
    let report = machine(&fx);
    let runner = FakeRunner::new(&[(AiProvider::Codex, Reply::Stdout(codex_stdout(serde_json::json!({ "reviews": [] }))))]);
    let outcome = run_review(&request(&report, AiProvider::Claude, false, Duration::from_secs(120)), &runner, &AtomicBool::new(false));
    assert_eq!(runner.providers(), vec![AiProvider::Claude]);
    assert_eq!(outcome.state.status, AiStatus::Unavailable);
    assert_eq!(outcome.state.reason.as_deref(), Some("O Claude Code não está instalado."));
    assert!(outcome.reviews.is_empty());
}

#[test]
fn ac17_the_timeout_covers_the_whole_analysis_and_both_providers() {
    let fx = Fixture::new("ai-slow");
    let report = machine(&fx);
    let reviews = serde_json::json!({ "reviews": [entry("g1", "low", "delete")] });
    let runner = FakeRunner::new(&[
        (AiProvider::Claude, Reply::Slow(Duration::from_secs(30), claude_stdout(reviews.clone()))),
        (AiProvider::Codex, Reply::Slow(Duration::from_secs(30), codex_stdout(reviews))),
    ]);
    let started = Instant::now();
    let outcome = run_review(&request(&report, AiProvider::Claude, true, Duration::from_millis(600)), &runner, &AtomicBool::new(false));
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_secs(3), "gave up after {elapsed:?}");
    assert_eq!(outcome.state.status, AiStatus::Unavailable);
    assert_eq!(runner.providers(), [AiProvider::Claude]);
    assert_eq!(outcome.attempts.len(), 1, "do not audit a second call after the deadline");
    assert!(outcome.state.reason.as_deref().unwrap().starts_with("O Claude Code passou de 0 s sem responder"));
    assert!(outcome.reviews.is_empty());
}

#[test]
fn ac17_a_slow_provider_that_answers_in_time_is_accepted() {
    let fx = Fixture::new("ai-slow-ok");
    let report = machine(&fx);
    let reviews = serde_json::json!({ "reviews": [entry("g1", "low", "delete")] });
    let runner = FakeRunner::new(&[(AiProvider::Claude, Reply::Slow(Duration::from_millis(200), claude_stdout(reviews)))]);
    let outcome = run_review(&request(&report, AiProvider::Claude, true, Duration::from_secs(5)), &runner, &AtomicBool::new(false));
    assert_eq!(outcome.state.status, AiStatus::Done);
    assert!(outcome.state.duration_ms.unwrap() >= 200);
}

#[test]
fn ac17_no_provider_keeps_the_rules_only() {
    let fx = Fixture::new("ai-none");
    let report = machine(&fx);
    let runner = FakeRunner::new(&[]);
    let outcome = run_review(&request(&report, AiProvider::None, true, Duration::from_secs(120)), &runner, &AtomicBool::new(false));
    assert!(runner.calls.borrow().is_empty());
    assert_eq!(outcome.state.status, AiStatus::Off);

    let settings = Settings { ai_provider: AiProvider::None, ..Settings::default() };
    assert_eq!(ai_service::initial_state(&settings).status, AiStatus::Off);
    // AC-03/AC-17: com provedor, a lista nasce "IA analisando" (manual ou automática).
    assert_eq!(ai_service::initial_state(&Settings::default()), AiReviewState::pending(AiProvider::Claude));
}

#[test]
fn ac17_a_real_process_past_the_deadline_is_stopped() {
    let fx = Fixture::new("ai-kill");
    let work = fx.dir("work");
    let ping = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join(r"System32\PING.EXE");
    let invocation = Invocation { program: ping, args: vec!["-n".into(), "30".into(), "127.0.0.1".into()], workdir: work.clone(), scratch: work };
    let started = Instant::now();
    let result = provider::run_process(&invocation, "", Instant::now() + Duration::from_millis(800), &AtomicBool::new(false));
    assert_eq!(result, Err(ProviderFailure::TimedOut));
    assert!(started.elapsed() < Duration::from_secs(5));

    let missing = Invocation { program: fx.path("nope.exe"), args: Vec::new(), workdir: fx.path("work"), scratch: fx.path("work") };
    let result = provider::run_process(&missing, "", Instant::now() + Duration::from_secs(5), &AtomicBool::new(false));
    assert_eq!(result, Err(ProviderFailure::NotInstalled));
}

// ---------------------------------------------------------------- AC-33: tokens no log

#[test]
fn ac33_each_ai_call_writes_its_tokens_to_the_audit_log() {
    let fx = Fixture::new("ai-audit");
    let report = machine(&fx);
    let reviews = serde_json::json!({ "reviews": [entry("g1", "low", "delete")] });
    let runner = FakeRunner::new(&[
        (AiProvider::Claude, Reply::Fail(ProviderFailure::TimedOut)),
        (AiProvider::Codex, Reply::Stdout(codex_stdout(reviews))),
    ]);
    let outcome = run_review(&request(&report, AiProvider::Claude, true, Duration::from_secs(120)), &runner, &AtomicBool::new(false));
    let data = fx.dir("appdata");
    for attempt in &outcome.attempts {
        history::audit(&data, 1, &AuditEvent::ai_review(report.started_at_ms, attempt, &outcome.state));
    }
    let lines: Vec<serde_json::Value> = fs::read_to_string(data.join(AUDIT_FILE))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["kind"], "ai-review");
    assert_eq!(lines[0]["provider"], "claude");
    assert_eq!(lines[0]["accepted"], false);
    assert_eq!(lines[1]["provider"], "codex");
    assert_eq!(lines[1]["accepted"], true);
    assert_eq!(lines[1]["inputTokens"], 11671);
    assert_eq!(lines[1]["outputTokens"], 111);
    assert_eq!(lines[1]["toolCalls"], 0);
    assert_eq!(lines[1]["sentItems"], 3);
}

// ---------------------------------------------------------------- smoke opcional com as CLIs reais

/// Smoke manual com a CLI real (gasta tokens): `cargo test --test ai_review -- --ignored --nocapture`.
/// Confere a resposta, as chamadas de ferramenta (0) e as pastas de sessão antes e depois.
#[test]
#[ignore]
fn real_cli_smoke_leaves_no_session_behind() {
    let fx = Fixture::new("ai-real");
    let report = machine(&fx);
    let home = PathBuf::from(std::env::var("USERPROFILE").unwrap());
    let snapshot = |dir: &Path| -> Vec<String> {
        let mut found = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(next) = stack.pop() {
            for entry in fs::read_dir(&next).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path.clone());
                }
                found.push(path.display().to_string());
            }
        }
        found
    };
    for provider in [AiProvider::Claude, AiProvider::Codex] {
        let claude_before = snapshot(&home.join(r".claude\projects"));
        let codex_before = snapshot(&home.join(r".codex\sessions"));
        let request = request(&report, provider, false, Duration::from_secs(120));
        let outcome = run_review(&request, &provider::CliRunner::default(), &AtomicBool::new(false));
        let claude_new: Vec<String> = snapshot(&home.join(r".claude\projects"))
            .into_iter()
            .filter(|p| !claude_before.contains(p) && p.contains("aioson-os-monitor-ai"))
            .collect();
        // Outras sessões do Codex podem gravar ao mesmo tempo: conta só as que rodaram na pasta da chamada.
        let codex_new: Vec<String> = snapshot(&home.join(r".codex\sessions"))
            .into_iter()
            .filter(|p| !codex_before.contains(p) && fs::read_to_string(p).is_ok_and(|text| text.contains("aioson-os-monitor-ai")))
            .collect();
        println!("{provider:?}: {:?} attempts={:?}", outcome.state, outcome.attempts);
        for review in outcome.reviews.values() {
            println!("  {:?} {:?}: {}", review.risk, review.applied, review.explanation);
        }
        assert_eq!(outcome.state.status, AiStatus::Done, "{provider:?}");
        assert!(outcome.attempts.iter().all(|a| a.tool_calls == 0));
        assert!(claude_new.is_empty(), "new Claude session: {claude_new:?}");
        assert!(codex_new.is_empty(), "new Codex session: {codex_new:?}");
    }
}

#[test] // AC-MS-05 AC-MS-08 AC-MS-10 AC-MS-11 AC-MS-12 AC-MS-13 AC-MS-14 AC-MS-16
fn disk_calls_match_preview_and_only_allow_explicit_backup_for_an_explicit_primary() {
    use aioson_os_monitor_lib::ai::selection::{Models, Preference};
    let fx = Fixture::new("model-order");
    let report = machine(&fx);
    let claude = AiProvider::Claude;
    let codex = AiProvider::Codex;
    for (primary, backup) in [(claude, codex), (codex, claude)] {
        for (explicit, explicit_backup, enabled, count) in [
            (true, false, true, 1), (true, true, true, 2), (false, false, true, 2),
            (false, true, true, 2), (true, true, false, 1),
        ] {
            let pick = |provider| {
                let requested = if provider == primary { explicit } else { explicit_backup };
                if requested {
                    let (id, level) = if provider == codex { ("disk-b", "high") } else { ("disk-a", "medium") };
                    Preference { model: Some(id.into()), effort: Some(level.into()) }
                } else { Preference::default() }
            };
            let mut pairs = Models { claude: pick(claude), codex: pick(codex) };
            let mut req = request(&report, primary, enabled, Duration::from_secs(10));
            req.selection = Selection::new(primary, enabled, Duration::from_secs(10), &pairs, &Default::default());
            pairs.codex = Preference::default();
            pairs.claude = Preference::default();
            let preview = req.selection.preview();
            let runner = FakeRunner::new(&[]);
            let result = run_review(&req, &runner, &AtomicBool::new(false));
            assert_eq!(result.state.status, AiStatus::Unavailable);
            assert_eq!(runner.providers(), [primary, backup][..count]);
            assert_eq!(preview.iter().filter(|step| step.command.is_some()).count(), count);
            for (index, target) in runner.targets.borrow().iter().enumerate() {
                let command = preview[index].command.as_ref().unwrap();
                assert_eq!(target.preference, pick(target.provider));
                let call = provider::prepare_selected(target, "test".into(), &fx.dir("calls"), "{}").unwrap();
                let args = call.args;
                if let Some(model) = &target.preference.model {
                    assert!(args.windows(2).any(|w| w[0] == "--model" && &w[1] == model));
                    assert!(command.contains(&format!("--model {model}")));
                    let flag = if target.provider == claude { "medium" } else { r#"model_reasoning_effort="high""# };
                    assert!(args.iter().any(|arg| arg == flag) && command.contains(flag));
                } else {
                    assert!(!args.iter().any(|arg| arg == "--model"));
                    assert_eq!(args.iter().any(|arg| arg == "low"), target.provider == claude);
                }
            }
        }
    }
    let mut req = request(&report, claude, false, Duration::from_secs(10));
    req.selection.targets[0].preference.model = Some("no-effort".into());
    let call = provider::prepare_selected(&req.selection.targets[0], "test".into(), &fx.dir("calls"), "{}").unwrap();
    assert!(!call.args.iter().any(|arg| arg == "--effort"));
    assert!(!req.selection.preview()[0].command.as_ref().unwrap().contains("--effort"));
}

#[test] // AC-MS-03 AC-MS-13 AC-MS-14 AC-MS-16
fn removed_version_is_skipped_until_it_returns_and_cancelled_answers_never_win() {
    use aioson_os_monitor_lib::ai::catalog::{CatalogState, Model};
    let catalog = CatalogState::default();
    let settings = &mut Settings::default();
    settings.ai_models.claude.model = Some("pinned".into());
    settings.ai_models.codex.model = Some("reserve".into());
    let fx = Fixture::new("model-removed");
    let report = machine(&fx);
    let mut req = request(&report, AiProvider::Claude, true, Duration::from_secs(10));
    for (name, expected) in [("other", vec![AiProvider::Codex]), ("pinned", vec![AiProvider::Claude, AiProvider::Codex])] {
        let query = catalog.begin(AiProvider::Claude, name.into()).unwrap();
        catalog.finish(query, Ok(vec![Model { id: name.into(), name: name.into(), efforts: vec![] }])).unwrap();
        req.selection = Selection::from_settings(settings, &catalog);
        let runner = FakeRunner::new(&[]);
        run_review(&req, &runner, &AtomicBool::new(false));
        assert_eq!(runner.providers(), expected);
    }
    let cancelled = AtomicBool::new(true);
    let runner = FakeRunner::new(&[]);
    run_review(&req, &runner, &cancelled);
    assert!(runner.providers().is_empty());
    struct Late;
    impl AiRunner for Late {
        fn run(&self, target: &Target, _: &str, _: Instant, cancel: &AtomicBool) -> Result<String, ProviderFailure> {
            assert_eq!(target.provider, AiProvider::Claude);
            cancel.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(claude_stdout(serde_json::json!({"reviews": [entry("g1", "low", "delete")]})))
        }
    }
    let result = run_review(&req, &Late, &AtomicBool::new(false));
    assert_eq!(result.state.status, AiStatus::Unavailable);
    assert_eq!(result.attempts.len(), 1);
}

#[test] // AC-MS-10 AC-MS-11 AC-MS-12 AC-MS-13 AC-MS-14 AC-MS-15 AC-MS-16
fn disk_and_pressure_obey_the_same_deadline_and_exact_fallback_when_models_disappear() {
    use aioson_os_monitor_lib::ai::catalog::{CatalogState, Model};
    use aioson_os_monitor_lib::ai::selection::{Models, Preference};
    use aioson_os_monitor_lib::pressure::advisor::consult;
    let fx = Fixture::new("frozen-selection");
    let report = machine(&fx);
    let cancel = AtomicBool::new(false);
    let claude = AiProvider::Claude;
    let codex = AiProvider::Codex;
    for (primary, backup) in [(claude, codex), (codex, claude)] {
        for (missing, explicit_backup, fails, expected) in [
            (Some(primary), false, false, vec![]),
            (Some(primary), true, false, vec![backup]),
            (Some(backup), true, true, vec![primary]),
            (None, true, false, vec![primary]),
            (None, true, true, vec![primary, backup]),
        ] {
            let catalog = CatalogState::default();
            if let Some(provider) = missing {
                let query = catalog.begin(provider, "complete".into()).unwrap();
                let replacement = Model { id: "new".into(), name: "New".into(), efforts: vec![] };
                catalog.finish(query, Ok(vec![replacement])).unwrap();
            }
            let pair = |provider| {
                if provider == backup && !explicit_backup { return Preference::default() }
                let id = if provider == claude { "version-a" } else { "version-b" };
                Preference { model: Some(id.into()), effort: Some("low".into()) }
            };
            let mut pairs = Models { claude: pair(claude), codex: pair(codex) };
            let mut req = request(&report, primary, true, Duration::from_secs(5));
            req.selection = Selection::new(primary, true, Duration::from_secs(5), &pairs, &catalog);
            // A later settings change only affects the next analysis.
            pairs.codex = Preference::default();
            pairs.claude = Preference::default();
            let winner = expected.last().copied().filter(|p| !fails || *p != primary);
            for pressure in [false, true] {
                let replies = winner.map(|provider| {
                    let data = if pressure {
                        serde_json::json!({"summary":"Idle","actions":[],"guides":[]})
                    } else {
                        serde_json::json!({"reviews": [entry("g1", "low", "delete")]})
                    };
                    let output = if provider == claude { claude_stdout(data) } else { codex_stdout(data) };
                    (provider, Reply::Stdout(output))
                });
                let runner = FakeRunner::new(replies.as_slice());
                let responder = if pressure {
                    consult("test", &req.selection, &runner, &cancel).provider
                } else {
                    run_review(&req, &runner, &cancel).state.provider
                };
                assert_eq!(runner.providers(), expected);
                assert_eq!(responder, winner);
                assert!(runner.deadlines.borrow().windows(2).all(|w| w[0] == w[1]));
                for target in runner.targets.borrow().iter() {
                    assert_eq!(target.preference, pair(target.provider));
                }
            }
        }
    }
}

#[test] // AC-MS-11 AC-MS-13 AC-MS-14 AC-MS-16
fn refusal_is_sanitized_and_a_new_review_uses_the_new_pair_only() {
    use aioson_os_monitor_lib::ai::catalog::CatalogState;
    use aioson_os_monitor_lib::ai::selection::Preference;
    let report = machine(&Fixture::new("retry-model"));
    let cancel = AtomicBool::new(false);
    let mut settings = Settings::default();
    settings.ai_models.claude = Preference { model: Some("version-a".into()), effort: Some("low".into()) };
    for model in ["version-a", "version-b"] {
        settings.ai_models.claude.model = Some(model.into());
        let mut req = request(&report, AiProvider::Claude, true, Duration::from_secs(30));
        req.selection = Selection::from_settings(&settings, &CatalogState::default());
        let runner = FakeRunner::new(&[(AiProvider::Claude, Reply::Fail(ProviderFailure::Failed(
            "model refused: private test detail".into(),
        )))]);
        let result = run_review(&req, &runner, &cancel);
        assert_eq!(runner.providers(), vec![AiProvider::Claude]);
        assert_eq!(runner.targets.borrow()[0].preference.model.as_deref(), Some(model));
        assert_eq!(runner.targets.borrow()[0].preference.effort.as_deref(), Some("low"));
        let reason = result.state.reason.unwrap();
        assert!(reason.contains("modelo ou esforço solicitado") && reason.contains("reserva"));
        assert!(!reason.contains("private") && !reason.contains(model));
    }
    let runner = FakeRunner::new(&[(AiProvider::Codex, Reply::Fail(ProviderFailure::Cancelled))]);
    let req = request(&report, AiProvider::Codex, true, Duration::from_secs(30));
    let result = run_review(&req, &runner, &cancel);
    assert_eq!(runner.providers(), vec![AiProvider::Codex]);
    assert_eq!(result.state.status, AiStatus::Unavailable);
    let empty = ReviewRequest {
        candidates: &[],
        selection: Selection::from_settings(&settings, &CatalogState::default()),
        now_ms: now_ms(),
    };
    let runner = FakeRunner::new(&[]);
    assert_eq!(run_review(&empty, &runner, &cancel).state.provider, None);
    assert!(runner.providers().is_empty());
}

#[test] // AC-MS-10 AC-MS-14 AC-MS-16
#[ignore = "Uses the installed Codex CLI with one synthetic item"]
fn selected_model_live_disk_review() {
    use aioson_os_monitor_lib::ai::selection::{Models, Preference};
    let models = Models {
        codex: Preference { model: Some("gpt-6-luna".into()), effort: Some("high".into()) },
        ..Models::default()
    };
    let selection = Selection::new(AiProvider::Codex, false, Duration::from_secs(180), &models, &Default::default());
    let preview = selection.preview();
    let command = preview[0].command.as_deref().unwrap();
    assert!(command.contains("--model gpt-6-luna") && command.contains(r#"model_reasoning_effort="high""#));
    let candidates = [synthetic(catalog::NODE_MODULES, 1, 42_000_000)];
    let req = ReviewRequest { candidates: &candidates, selection, now_ms: now_ms() };
    let outcome = run_review(&req, &provider::CliRunner::default(), &AtomicBool::new(false));
    assert_eq!(outcome.attempts.len(), 1);
    assert_eq!(outcome.attempts[0].tool_calls, 0);
    assert_eq!(outcome.state.provider, Some(AiProvider::Codex), "{:?}", outcome.state.reason);
    assert_eq!(outcome.state.status, AiStatus::Done);
    assert!(outcome.state.reason.is_none());
    assert_eq!(outcome.state.reviewed_count, 1);
}
