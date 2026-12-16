use aioson_os_monitor_lib::ai::catalog::{CatalogError, CatalogState, discover};
use aioson_os_monitor_lib::settings::AiProvider::{Claude, Codex, None as Off};
use serde_json::{Value, json};

fn codex_page(cursor: Value) -> Value {
    json!({"data":[
        {"model":"text-1","displayName":"<b>Safe text</b>","inputModalities":["text"],
         "supportedReasoningEfforts":[{"reasoningEffort":"medium"},{"reasoningEffort":"persistent"},
          {"reasoningEffort":"ultra"},{"reasoningEffort":"medium"}]},
        {"model":"hidden","hidden":true,"inputModalities":["text"]},
        {"model":"images","inputModalities":["image"]},
        {"model":"--config","inputModalities":["text"]}
    ],"nextCursor":cursor})
}

#[test] // AC-MS-01 AC-MS-02
fn catalog_uses_only_control_messages_and_filters_non_text_and_unsafe_options() {
    let mut requests = vec![];
    let models = discover(Codex, |request| {
        requests.push(request.clone());
        Ok(match request["method"].as_str().unwrap() {
            "initialize" | "initialized" => json!({}),
            "account/read" => json!({"account":{"type":"chatgpt"}}),
            "model/list" if request["params"]["cursor"].is_null() => codex_page(json!("page2")),
            "model/list" => {
                assert_eq!(request["params"]["cursor"], "page2");
                let mut next = codex_page(Value::Null);
                next["data"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"model":"text-2","inputModalities":["text"]}));
                next
            }
            _ => panic!("unexpected request"),
        })
    })
    .unwrap();
    assert_eq!(requests.len(), 5);
    assert!(requests.iter().all(|r| !r.to_string().contains("prompt")));
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].name, "<b>Safe text</b>");
    assert_eq!(models[0].efforts, ["medium", "ultra"]);
    assert_eq!(models[1].id, "text-2");
}

#[test] // AC-MS-02
fn claude_deduplicates_resolved_versions_and_keeps_default_separate() {
    let models = discover(Claude, |request| {
        assert_eq!(request["type"], "control_request");
        assert_eq!(request["request"], json!({"subtype":"initialize"}));
        Ok(json!({"models":[
            {"value":"default","resolvedModel":"version-1"},
            {"value":"fast","resolvedModel":"version-1","supportedEffortLevels":["low","high","other"]},
            {"value":"version-1","resolvedModel":"version-1"},
            {"value":"version-2","supportsEffort":false,"supportedEffortLevels":["low"]},
            {"value":"invalid\nvalue"}
        ]}))
    }).unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].id, "version-1");
    assert_eq!(models[0].efforts, ["low", "high"]);
    assert!(models[1].efforts.is_empty());
}

#[test] // AC-MS-01 AC-MS-03
fn incomplete_or_repeated_pages_cannot_confirm_removal() {
    for damaged_page in [
        json!({"data":[{"model":"one","inputModalities":["text"]}]}),
        json!({"data":[{"model":"one","inputModalities":["text"]},{}],"nextCursor":null}),
    ] {
        let incomplete = discover(Codex, |request| match request["method"].as_str() {
            Some("model/list") => Ok(damaged_page.clone()),
            _ => Ok(json!({})),
        });
        assert_eq!(incomplete.unwrap_err(), CatalogError::Failed);
    }
    let result = discover(Codex, |r| match r["method"].as_str() {
        Some("model/list") => Ok(codex_page(json!("same-cursor"))),
        _ => Ok(json!({})),
    });
    assert_eq!(result.unwrap_err(), CatalogError::Failed);
    assert_eq!(
        discover(Claude, |_| Ok(json!({"models":[]}))).unwrap_err(),
        CatalogError::Empty
    );
    assert_eq!(
        discover(Codex, |_| Ok(
            json!({"requiresOpenaiAuth":true,"account":null})
        ))
        .unwrap_err(),
        CatalogError::Access
    );
    assert_eq!(
        discover(Off, |_| panic!("no calls when off")).unwrap_err(),
        CatalogError::Cancelled
    );
}

#[test] // AC-MS-02 AC-MS-03
fn alias_changes_do_not_relabel_a_saved_version_and_partial_results_are_not_cached() {
    let state = CatalogState::default();
    let load = |version: &str| {
        discover(Claude, |_| {
            Ok(json!({"models": [
                {"value":"fast","resolvedModel":version,"supportedEffortLevels":["medium"]}
            ]}))
        })
    };
    let old = state.begin(Claude, "old".into()).unwrap();
    let original = state.finish(old, load("v1")).unwrap();
    let new = state.begin(Claude, "new".into()).unwrap();
    let updated = state.finish(new, load("v2")).unwrap();
    assert_eq!(original[0].id, "v1");
    assert_eq!(updated[0].id, "v2");
    let empty = state.begin(Claude, "empty".into()).unwrap();
    assert_eq!(
        state.finish(empty, Ok(vec![])).unwrap_err(),
        CatalogError::Empty
    );
    assert_eq!(state.snapshot(Claude).unwrap()[0].id, "v2");
}

#[test] // AC-MS-03
fn stale_refresh_and_temporary_failure_preserve_the_last_complete_catalog() {
    let state = CatalogState::default();
    let first = state.begin(Claude, "one".into()).unwrap();
    let second = state.begin(Claude, "two".into()).unwrap();
    let versions = |id: &str| discover(Claude, |_| Ok(json!({"models":[{"value":id}]})));
    state.finish(second, versions("available")).unwrap();
    assert_eq!(
        state.finish(first, versions("stale")).unwrap_err(),
        CatalogError::Cancelled
    );
    let failed = state.begin(Claude, "three".into()).unwrap();
    assert!(state.finish(failed, Err(CatalogError::Timeout)).is_err());
    assert_eq!(state.snapshot(Claude).unwrap()[0].id, "available");
    assert!(state.snapshot(Codex).is_none());
    let late = state.begin(Claude, "four".into()).unwrap();
    state.cancel(Claude, "four");
    assert!(state.finish(late, versions("late")).is_err());
    assert_eq!(state.snapshot(Claude).unwrap()[0].id, "available");
    let fresh = state.begin(Claude, "five".into()).unwrap();
    state.finish(fresh, versions("returned")).unwrap();
    assert_eq!(state.snapshot(Claude).unwrap()[0].id, "returned");
}
