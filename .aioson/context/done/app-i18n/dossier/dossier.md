---
feature_slug: app-i18n
schema_version: "1.2"
created_by: dossier-init
created_at: 2026-12-10T02:40:20.516Z
status: active
classification: MEDIUM
last_updated_by: dossier-init
last_updated_at: 2026-12-10T02:40:20.516Z
bootstrap_hash: 4898a8bf9cb4
---
## Why

Hoje todo texto que o Aioson OS Monitor mostra está escrito em português direto no código das telas e do backend Rust, e o README público avisa que "The UI is in Brazilian Portuguese". Esta feature faz o app falar português ou inglês, com o idioma vindo do Windows na primeira abertura e trocável em Configurações, e guarda todos os textos em um arquivo por idioma (`pt-BR.json`, `en.json`). Acrescentar outro idioma no futuro passa a ser copiar um desses arquivos, traduzir e gerar o app de novo, sem mexer em código.

## What

_(não encontrado — preencher manualmente)_

## Code Map

```yaml
files: []
modules: []
patterns: []
```

## Rules & Design-Docs aplicáveis

_(populado via dossier:link-rule)_

## Agent Trail

_(12 older Agent Trail entries, 2026-12-09 to 2026-12-10, are in [dossier-trail-archive.md](dossier-trail-archive.md); phases they name: 1, 2, 3, 4, 5. Read it for an earlier phase's evidence, verdict or decision.)_

<!-- sha256:8d2ab80fe254e2aea89615be045bae28d8c40f4489d37b1c75bff0eb6d64e081 -->
**2026-12-10T06:03:43.047Z** | @dev | _Agent Trail_

Phase 4 implemented CAP-app-i18n-catalog/backend-text/ai (AC-app-i18n-06, -07 review, -14, -15): scan rules carry only id/category/source_key/via and read label/explanation/regen_cost/action from rule.{id}.* (31 rules, 124 keys; RuleInfo custom Serialize keeps the JSON shape and serializes in the active language; set_language re-emits scan-updated so an open list relocalizes); scan/batch/quarantine/app_state/monitor/elevated/settings/lib/ai backend messages via catalog (prefixes scan., batch_exec., quarantine_op., busy., monitor., elevated., ai., rule.; text constants became keys, tests compare the pt literal); elevated child gets --lang <tag> and resolves it with with_language (no global switch); AI prompt asks explanation/regenCost 'no idioma {name} ({tag})' via i18n::output_language/Catalog::language_label; screens (+page, review, batch, history, quarantine, AutoCleanWidget, BatchSummary, CandidateDetail, CandidateList, ConfirmModal, DiskRuler, ScanNowButton, Toast, Tour, auto-clean/batch/review/quarantine/format.ts) via t() (~350 keys). Verification: vitest focused 53/53, npm test 274/274, svelte-check 0/0, cargo --test ai_review 30, scan_rules 29, batch_execution 21, quarantine_flow 16, i18n_catalog 16; full cargo --no-fail-fast green except known OBS-7a6acc ac_pg_11 (passes run directly 5/5); clippy clean; rules:check RULES=OK. Production smoke (release binary, npx tauri build --no-bundle): i18n.spec 5/5 incl. new English scan->review detail (English rule text, 'Contains .git: git repository.')->batch with delete+quarantine on D:->Cleanup->History->Quarantine->Dashboard->tour with no Portuguese (stricter detector checked on pt/en samples); pt-BR smoke AC-03/44/45/46, AC-08..21 scan list, AC-19 rule text detail, AC-32, AC-25 quarantine, AC-47 tour 6/6. Deviations: monitor/mod.rs deferred the scan by comparing the error text to SCAN_BLOCKED_BY_BATCH (RULE-07) -> now checks state.operation(); away.ts dayClock (Phase 5 file) localized because AutoCleanWidget shows it on the Dashboard; tests batch_execution/quarantine_flow/pressure_autoclean compare pt literals instead of the old text constants; PressureStrip (Dashboard) and MEMORY_STATE_LABEL (topbar) stay for Phase 5 and the e2e excludes the pressure strip; scan labels/protection/unread reasons are produced at scan time, so a list scanned before a switch keeps them until the next analysis (rule texts follow live); package-manager rule via marker 'comando da ferramenta' kept (always replaced by the real command, never shown)

<!-- sha256:e73ccabdc17b865df650316f57fe5d049fdaa3fe9d946aa8f57a1f13c12d4446 -->
**2026-12-10T06:03:53.841Z** | @dev | _Agent Trail_

Phase 4 closed; next: phase 5. Decisions not on disk: Backend keys use prefixes scan., batch_exec., quarantine_op., busy., monitor., elevated., ai., rule.{id}.{label,explanation,regen_cost,action}; screen keys from the frontend use batch./quarantine./review./dashboard./candidate./history./tour. (do not reuse batch.* or quarantine.* for backend). Text constants (SKIP_*, CANCELLED, UAC_REFUSED, NOT_STARTED, busy consts, LINK_INSIDE, COPY_MISMATCH, NOT_IN_QUARANTINE, RETRY_BUSY) now hold keys: call i18n::t(CONST); tests compare the pt literal. Phase 5 advisor should reuse i18n::output_language() ('English (en)') like ai/payload.rs. The elevated child resolves --lang with with_language, never i18n::apply (tests share the process). Some files are CRLF or mixed: the scratch applier tolerates it, Edit tool works. e2e helper portugueseIn() in tests/e2e/i18n.spec.ts strips paths and the pressure strip; Phase 5/6 should drop the pressure-strip exclusion once PressureStrip is translated. Release build took 9.5 min this time.

<!-- sha256:609f06a0cf2a6190e813b1780e594b42783595182cc409d5a3cd1b91f31c428a -->
**2026-12-10T06:06:27.537Z** | @dev | _Agent Trail_

Phase 5 preflight: CAP-app-i18n-catalog/backend-text/ai; AC-app-i18n-05 (pressure notifications text+buttons re-registered on switch), -06 (pressure/docker/emergency/ladder/notice backend text), -07 (advisor output language via i18n::output_language); write paths: plan Phase 5 list (health/report/docker/alert/tray/settings-pressure screens, Away*/Docker*/Pressure*/Relief*/WorkTree/LastStop/SessionNotice/NeverTouch components, away/docker/pressure*.ts, src-tauri docker/* and pressure/*) plus locales/{pt-BR,en}.json and tests/e2e/i18n.spec.ts (AC-17 English labels, drop pressure-strip exclusion); focused check: vitest health-page/docker-page/pressure/docker + cargo --test pressure_advisor --test pressure_notice; smoke: release binary in English via tests/e2e/i18n.spec.ts (Health, Docker, tray popover, alert)

<!-- sha256:e93a71cb94a8a0400ff1cbf3248e41b9be8e5108924ff87ffd2dcc2444489a4a -->
**2026-12-10T06:38:52.177Z** | @dev | _Agent Trail_

Implemented Phase 5 CAP-app-i18n-catalog/backend-text/ai (AC-app-i18n-05 pressure notifications, -06, -07 advisor) via 5 disjoint file groups merged into locales (+843 keys, prefixes pressure_notify., session_notice., advisor_be., autoclean_be., away_be., emergency_be., ladder_be., relief_be., trees_be., pressure_be., docker_be., docker., docker_steps., pressure., ladder., health., health_report., work_tree., pressure_ruler., pressure_strip., relief., last_stop., away., alert., tray_popover., pressure_settings., advisor., session_notice_ui., never_touch.): pressure alerts.rs register_actions (Desfazer/Ver detalhes) re-registered in settings::set_language; session notices written in the active language at creation; advisor prompt asks output in i18n::output_language() (instructions stay internal); docker/pressure backend errors, refusals, reasons, origins, ladder/emergency texts via catalog; screens Health, away report, Docker, alert, tray popover, pressure settings, Away*/Pressure*/Relief*/WorkTree/LastStop/SessionNotice/NeverTouch, away/docker/pressure*.ts via t(); MEMORY_STATE_LABEL/AWAY_CAN read the catalog on access; +layout away toasts via awayOnToast/awayKeptToast. Verification: npm vitest 299/299 (25 files), svelte-check 0/0, cargo test --no-fail-fast all green except known OBS-7a6acc ac_pg_11 (spawned ping inherits BelowNormal from the braked parent tree; environment), clippy clean, rules:check RULES=OK (MED: pressure/trees.rs 501 logic lines). Production smoke (release binary, npx tauri build --no-bundle 9 min): i18n.spec 6/6 incl. new English Health/away report/pressure settings/Docker/tray popover/emergency window + Dashboard pressure strip with no Portuguese (pressure-strip exclusion dropped; detector now also strips ASCII hyphenated project names like aioson-com); pressure.spec pt-BR 6/7 (phase 2 refused its precondition: machine memory 52.9% < 57%, environment). Deviations: docker/wsl.rs, pressure/autoclean_service.rs, tests pressure_autoclean/pressure_config/pressure_trees/pressure_emergency/pressure_ladder and src/routes/+layout.svelte touched (Portuguese shown on screen, no other owner); never-touch removal matches the label in any embedded language (has_label) because the label is now translated (RULE-07); BUILTIN_NEVER_TOUCH const became builtin_never_touch(); docker.ts constants became functions; intentional pt left: AI prompt internals (advice.rs), legacy pt-prefix recognition (away_report.rs), non-Windows stubs; AC-05 pressure toast proven by unit tests plus Phase 1 re-register smoke (no live pressure toast smoke)

<!-- sha256:b35c8a44549632ad71fe00bbbf398fef539e869e02ac0e48d4bc79f3e5b7d3d9 -->
**2026-12-10T06:38:58.181Z** | @dev | _Agent Trail_

Phase 5 closed; next: phase 6. Decisions not on disk: Phase 5 split into 5 parallel groups with disjoint files writing key fragments merged by a scratch script (locales are the only shared file). Never-touch removal now matches has_label() in any embedded language; the frontend sends neverTouchKey() in fixed pt form, which still works. Known env reds: cargo ac_pg_11 (OBS-7a6acc, inherited BelowNormal priority) and pressure.spec phase 2 needs machine memory above 57%. e2e must close the installed app (Stop-Process) and restart it minimized afterwards. Phase 6 should reuse portugueseIn() (now strips ASCII hyphenated names) and consider a live pressure-toast smoke for AC-05 if feasible; pressure/trees.rs is at 501 logic lines (split before adding).

<!-- sha256:f94fdafbe17c6cbd5b6a0b4b24cde94ae58b621de904c0e98d7952c57ce02cfd -->
**2026-12-10T07:32:43.980Z** | @dev | _Agent Trail_

Phase 6 implemented CAP-app-i18n-catalog (AC-app-i18n-13, AC-app-i18n-16): tests/e2e/i18n.spec.ts new AC-13 test sweeps every main screen (Dashboard, Health, away report, pressure settings, Review, Docker, Quarantine, History, Settings), the away modal, the tray popover and the emergency window in pt-BR, switches to English live in Settings, sweeps again (no Portuguese in the whole window body) and switches back to pt-BR live; clippedIn() fails on buttons/links/labels/headings/chips whose text overflows its box in either language; screenshots per screen/language reviewed visually (no clipping/overlap from translation). README: Languages section (pt-BR + English, follows Windows, Settings > Language live, how to add a language: copy pt-BR.json to <tag>.json, _meta.name, translate values keeping keys/{placeholders}/one-other, build fails naming file and key), locales/ and i18n/ in Project layout, caption no longer says UI is Portuguese-only. Bug found by the sweep and fixed: Docker screen kept the pt reading after a switch (engine note, prune reason) -> backend cache tagged with the language and the whole read_status runs with_language(start language), so a read crossing the switch is never served as the new language; frontend refreshDockerStatus keys in-flight reads by language, ignores an answer from another language, and the Docker page drops a status read in another language on mount (forgetStatusFromOtherLanguage); tests docker-page.test.ts AC-app-i18n-13 x2 (verified failing without the fix). Detector: language self-name 'Português (Brasil)' ignored (AC-03 by design). Verification: npm test 300/300 + new docker cases (302), svelte-check 0/0, cargo test --no-fail-fast all green (ac_pg_11 passes with the installed app closed), clippy 0, rules:check RULES=OK; release binary (npx tauri build --no-bundle): i18n.spec 7/7, smoke.spec pt-BR 18 passed 2 skipped (opt-in). ac:test-audit: AC-10 'weak' is a heuristic false negative (first mention is the header comment; asserting tests at src/lib/i18n.test.ts:24 and src-tauri/tests/i18n_catalog.rs:28-57), AC-16 evidence is QA manual inspection per PRD. Out-of-scope defects recorded, not fixed: OBS-d6a453 (top title on /settings/pressure shows Painel/Dashboard), OBS-086c23 (tray header wraps 'C:' at 300 px, both languages). Deviation: src/routes/docker/+page.svelte, src/lib/docker.ts, src-tauri/src/docker/service.rs touched in Phase 6 for the switch bug

<!-- sha256:00c3ea18846dd6cfa961db5126e2abe99f3b0ca8385a371a585d239dd6238611 -->
**2026-12-10T07:33:11.428Z** | @dev | _Agent Trail_

Phase 6 closed; next: QA. Decisions not on disk: Docker status texts are baked at read time: cache tagged with the language, read_status runs with_language(start), frontend keys in-flight reads by language. Out-of-scope defects OBS-d6a453 and OBS-086c23 recorded for the owner. ac:test-audit AC-10 weak is a heuristic false negative; AC-16 is QA manual inspection. Never put backticks inside double-quoted bash strings (node -e): bash executed them.

<!-- sha256:aab97cd580489ce7bbae40f93cc190e10999d66d70bd6114d4851593bd0d7b61 -->
**2026-12-10T07:57:37.004Z** | @qa | _Agent Trail_

QA verdict: PASS; CAP/AC evidence: 17/17 (vitest 301/301, svelte-check 0, cargo i18n/settings/ladder/docker/notice/scan/ai/advisor green except env ac_pg_11 OBS-7a6acc; AC-10 proven by real cargo check failure on a broken locales/qa-ZZ.json; AC-16 README inspected); production smoke: release binary i18n.spec 7/7 (live pt->en switch from Settings control, 3 windows + native titles, settings.json persisted, reopen in English, English toast with Review/Later in Windows notification DB); blockers: none. QA label-only edit: AC-app-i18n-10 prefixed on the two it() titles in src/lib/i18n.test.ts so Gate D audit binds the asserting tests

## Revision Requests

_(vazio)_
