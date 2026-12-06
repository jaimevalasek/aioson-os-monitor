---
feature: resource-pressure-guard
verdict: pass
verified_at: 2026-12-05T18:35:06Z
production_entry: src-tauri/target/release/clean-dev.exe (release build 2026-12-05 04:04 -03, newer than every source file), windows main "/" → "Saúde" (/health), "/settings/pressure", tray popover "/tray", driven over WebView2 CDP
---

# QA report — resource-pressure-guard

## Verdict and blocking findings

**PASS** (final QA return, 2026-12-05T18:35Z) — QA-F1 is corrected and independently re-verified on the release binary in **both** branches of the rule: physical-driven ("física (confirmada 29%)", phys 38.6 / commit 29.2) and commit-driven ("confirmada (física 41%)", phys 40.8 / commit 46.0, reproduced by committing 8 GB of untouched memory with `VirtualAlloc`). Strip, Saúde ruler and tray each name the driving source and the other value, within 1 pt of Windows (WMI); the rule `memória = max(física, confirmada)` and the thresholds are unchanged; the meter accessible name is still "Memória em N%". The correction diff touches only the packet's suspected paths (`pressure.ts`, `PressureStrip.svelte`, `PressureRuler.svelte`, `tray/+page.svelte`, their vitest files and `tests/e2e/pressure.spec.ts`); no backend file changed since the first QA, so the other 52 AC rows stand on their first-pass evidence. No blocking finding remains.

First-pass finding (resolved):

- **QA-F1 (Medium, misleading state — owner decision: fix the display, keep the rule) — RESOLVED.** The "memória %" the app shows is, per PRD Definições, `max(carga física, commit)` (`src-tauri/src/pressure/sampler.rs:30`). When commit is the higher one, the Painel strip, the tray and the ruler's big number show the commit % labeled only "memória", so it never matches Task Manager's "Memória" (physical) and the owner reads it as a wrong reading. Measured on this machine: app `memoryPct=75.9`, `physicalPct=68.6`, `commitPct=75.9`; Windows (WMI) physical 68.7%, commit 75%; strip/tray text "memória 75% · normal". The Saúde ruler shows the GB of both ("em uso 21,9 de 31,9 GB", "commit 38,6 de 50,9 GB") but not which one is driving the percentage. The backend already sends `physicalPct`/`commitPct` (`src/lib/pressure.ts:32-33`); only the UI is missing it.

Non-blocking notes (no correction requested):
- Low: kill modal says "Devolve 0,3 GB · 1 processos" (plural with 1). Refusal text of a direct `kill_trees` on a protected tree ends with "..".
- Advisory: visual implementation telemetry shows typeface "OS fallback" (no `@font-face`; pre-existing in the sibling feature's `src/app.html`, not introduced here) and 49 off-grid spacings. The "native confirm()" issue is a false positive: `confirm()` is a local function in `SessionNoticeSection.svelte:41` that opens the design-system modal.

## Correction packet

None open. The first-pass packet below is kept as history; re-verification evidence is in the AC-PG-30/31/32 rows.

### QA-F1 — memory % does not say which source is driving it (RESOLVED)
- AC: AC-PG-31, AC-PG-32, AC-PG-30
- Reproduction: `npm run tauri build`, then `npx playwright test --config=<folder with .aioson/context/features/resource-pressure-guard/qa/qa-walkthrough.spec.ts>` (test "QA health …" prints `MEMORY app memoryPct=… physicalPct=… commitPct=… | windows phys=… commit=…`); or open the release app on a machine where commit % > physical % and compare the Painel strip / tray "memória N%" with Task Manager → Processos → Memória.
- Expected: keep the PRD rule (`memória = max(física, commit)`, thresholds unchanged), but every place that shows the memory % names the driving source and shows the other one, e.g. "memória 76% · confirmada (física 68%)" — Painel strip (AC-PG-31), Saúde ruler header/meter label (AC-PG-32; the `role="meter"` accessible name must still start with "Memória em N%"), tray popover (AC-PG-30). When physical is the higher one: "memória 68% · física (confirmada 60%)".
- Observed: strip "memória 75%", tray "memória 75% · normal", ruler "76%", with commit 75.9% and physical 68.6%; no text says the number is commit.
- Suspected paths: `src/lib/components/PressureStrip.svelte`, `src/lib/components/PressureRuler.svelte`, `src/routes/tray/+page.svelte`, `src/lib/pressure.ts` (a shared `memorySourceText(sample)` helper), tests `src/lib/pressure.test.ts`, `src/routes/health/health-page.test.ts`, `src/routes/home-page.test.ts`; the e2e phase 1 regexes in `tests/e2e/pressure.spec.ts` (`/memória\s*\d+%/`, `/^Memória em \d+%$/`) must keep passing.

## CAP/AC evidence table

| CAP | AC | Result | Evidence |
|---|---|---|---|
| CAP-pressure-monitor | AC-PG-01 | PASS | e2e phase 1 on release binary: two `get_pressure_snapshot` from the hidden tray window ≥ 4 s apart, meter within 2 pts of PowerShell; QA walkthrough: app physical 68.6 / commit 75.9 vs WMI 68.7 / 75 |
| CAP-pressure-monitor | AC-PG-02 | PASS | `cargo test --test pressure_classify` 21/21 (79/80/90/95-for-10 s, exit below 85) |
| CAP-pressure-monitor | AC-PG-03 | PASS | `cargo test --test pressure_classify` (59 s no change, 60 s saturated, 98 % 5 min emergency); `vitest` pressure.test.ts |
| CAP-pressure-monitor | AC-PG-04 | PASS | Dev measurement on final release binary: 0.066 % avg CPU over 600 s, 34 MB (dossier 2026-12-05T04:22Z, OBS-9d6bc2); pressure thread above-normal priority in `pressure/service.rs`. QA re-measure (180 s) was blocked by a tool permission — accepted as measured evidence, not automated |
| CAP-play-trees | AC-PG-05 | PASS | e2e phase 1: row "cargo fake-build · fake-proj" with RAM/CPU/processes; `cargo test --test pressure_trees` 21/21 |
| CAP-play-trees | AC-PG-06 | PASS | e2e phase 1: `tree-origin` = "claude · sessão do fake-proj"; QA walkthrough kill modal names "claude · sessão do fake-proj" |
| CAP-play-trees | AC-PG-07 | PASS | `cargo test --test pressure_trees` (orphan/forgotten/duplicate, preview and same-target builds not marked); e2e phase 3 dead-parent tree marked and killed |
| CAP-play-trees | AC-PG-08 | PASS | QA walkthrough: `[data-aioson-id="outside-play"]` visible with 0 buttons; e2e phase 1 "fora do Play · só informação" |
| CAP-play-trees | AC-PG-09 | PASS | e2e phase 1: command shows `fake-build --token=•••`, page HTML has no secret; `pressure_trees` redaction tests; code: `redact.rs` used by trees.rs:610 and advice.rs (AI snapshot) |
| CAP-relief-ladder | AC-PG-10 | PASS | e2e phase 2: preventive brake read back by PowerShell (priority + EcoQoS off) |
| CAP-relief-ladder | AC-PG-11 | PASS | e2e phase 2: heaviest tree braked with EcoQoS read via `GetProcessInformation`; `pressure_ladder` 39/39 |
| CAP-relief-ladder | AC-PG-12 | PASS | e2e phase 2: "Desfazer" returns to preventive brake, "desfeito por você" |
| CAP-relief-ladder | AC-PG-13 | PASS | e2e phase 3: "Pausar" suspends newest heavy build only after modal (threads Suspended via PowerShell), "Retomar agora" releases |
| CAP-relief-ladder | AC-PG-14 | PASS | QA walkthrough: modal lists "1 processos", "Cancelar" leaves process alive, confirm kills it (pid gone) and audit `freedBytes=305037312`; `pressure_ladder` step-3 gating tests |
| CAP-relief-ladder | AC-PG-15 | PASS | QA walkthrough: after "Nunca tocar", "Encerrar…" disabled with title 'Na sua lista "nunca tocar". Só o freio é permitido.', "Frear" enabled; direct IPC `kill_trees` refused and process survived; code `relief.rs:542 may_pause_or_kill` used by ladder, kill, emergency |
| CAP-relief-ladder | AC-PG-16 | PASS | QA walkthrough: modal "Encerrar cargo fake-build em fake-proj?" + "o passo dele vai falhar. O app avisa claude · sessão do fake-proj"; e2e phase 3 |
| CAP-relief-ladder | AC-PG-17 | PASS | e2e phases 2 and 3: app killed with taskkill, reopen restores priority and resumes pause (journal) |
| CAP-relief-ladder | AC-PG-18 | PASS | QA walkthrough audit row: action, tree, mode, decidedBy owner, memory/CPU before and after; e2e phases 2–3 audits |
| CAP-relief-ladder | AC-PG-19 | PASS | `cargo test --test pressure_ladder` (refusal with reason, at most one retry, target kept) |
| CAP-relief-ladder | AC-PG-53 | PASS | code: pressure/* has no elevation path; `ConfirmedBatch::automatic` refuses `ItemAction::Elevated` (`batch/mod.rs:262`) and `autoclean::is_eligible` excludes `WINDOWS_TEMP`; `pressure_ladder`/`pressure_autoclean` |
| CAP-emergency | AC-PG-20 | PASS | e2e phase 4; `pressure_emergency` 28/28 (agent CLI never culprit, "nada que o app possa encerrar") |
| CAP-emergency | AC-PG-21 | PASS | e2e phase 4: alert window visible via `IsWindowVisible`, 15 s countdown, kill at 15 s |
| CAP-emergency | AC-PG-22 | PASS | e2e phase 4: "Cancelar" spares the build, rearmed countdown later |
| CAP-emergency | AC-PG-23 | PASS | `cargo test --test pressure_emergency` (away mode kills at once after the same check) |
| CAP-emergency | AC-PG-24 | PASS | e2e phase 4 "Pressão aliviada." with before/after; `pressure_emergency` 30 s wait and 3-per-episode cap |
| CAP-emergency | AC-PG-25 | PASS | `cargo test --test pressure_emergency` (50 % job-object cap, release after 60 s normal / "Desfazer", runaway-only kill) |
| CAP-session-notice | AC-PG-26 | PASS | e2e phase 4: install into sandboxed `CLEAN_DEV_AGENT_HOME`, owner files fingerprint unchanged; `pressure_notice` 14/14 (unreadable file, remove only own entry, exit < 1 s without app) |
| CAP-session-notice | AC-PG-27 | PASS | e2e phase 4: hook run as the fake CLI returns the pt-BR notice once, other session gets nothing |
| CAP-session-notice | AC-PG-28 | PASS | e2e phase 4 notice states; `pressure_notice` "não entregue" after 30 min |
| CAP-pressure-alerts | AC-PG-29 | PASS | `cargo test --test pressure_ladder` (one notification per episode/emergency/end); e2e phase 7 reads toast from wpndatabase |
| CAP-pressure-alerts | AC-PG-30 | PASS | QA-F1 return walkthrough `qa/qa-f1-return.spec.ts` on release binary, tray popover "/tray": "C: saudável 29,2 GB livres Nada pede ação. memória 39% · normal física (confirmada 29%) cpu 18% … Estou saindo…" (app phys 38.6 / commit 29.2, WMI 38.7 / 29); commit-driven run: "memória 46% · normal confirmada (física 41%)" (app 41.1 / 46.4, WMI 41.4 / 46); vitest health-page tray case "física (confirmada 40%)"; first-pass icon/tooltip evidence unchanged |
| CAP-pressure-alerts | AC-PG-31 | PASS | QA-F1 return walkthrough, Painel "/": strip "memória 39% física (confirmada 29%) cpu 6% normal nada freado · modo ausente desligado Abrir Saúde"; commit-driven: "memória 46% confirmada (física 41%) …" (WMI 41.1 / 46); e2e phase 1 (strip state + link to Saúde) PASS; vitest home-page strip "confirmada (física 69%)" |
| CAP-health-tab | AC-PG-32 | PASS | QA-F1 return walkthrough, "Saúde": meter accessible name "Memória em 39%"/"Memória em 46%", ruler "46% memória normal confirmada (física 41%) física 13,0 de 31,9 GB · 41% confirmada 24,3 de 52,9 GB · 46%" with thresholds 80/90/95 and "gravador de voo · últimos 10 min"; physical-driven run "física (confirmada 29%)"; e2e RG-boot + phase 1 (ruler, recorder, ladder, trees, "Fora do Play", app physical and commit each within 2 pts of PowerShell) PASS |
| CAP-health-tab | AC-PG-33 | PASS | `vitest` health-page.test.ts (loading, Play closed, process/memory read errors with "Tentar de novo", states) — 231/231 |
| CAP-health-tab | AC-PG-34 | PASS | QA walkthrough: `role="meter"` memory and CPU, never-touch "Remover" modal keeps focus after 6 Tab, `Esc` closes without removing; vitest reduced-motion countdown |
| CAP-away-mode | AC-PG-35 | PASS | e2e phase 5 "Estou saindo…" → 2 h → "Modo ausente até HH:MM" |
| CAP-away-mode | AC-PG-36 | PASS | e2e phase 5: step 2 pauses newest heavy build without modal; `pressure_away` 11/11 |
| CAP-away-mode | AC-PG-37 | PASS | e2e phase 5: mode survives killing the app, "Desligar" ends it; Windows-restart-after-logon path covered by `pressure_away` only (autostart not shipped yet — Dev noted owner smoke pending) |
| CAP-away-mode | AC-PG-38 | PASS | `cargo test --test pressure_away` (10 min idle → return) + vitest away.test.ts (modal with "Ver relatório", "Manter ligado", "Desligar"); real 10-min idle not exercised |
| CAP-away-mode | AC-PG-39 | PASS | e2e phase 5 report lists the absence; vitest empty "Nada aconteceu enquanto você estava fora." |
| CAP-ai-advisor | AC-PG-40 | PASS | e2e phase 6 with the real `claude` and `codex` CLIs (both passed); `pressure_advisor` 17/17 (one call, cancel on emergency) |
| CAP-ai-advisor | AC-PG-41 | PASS | e2e phase 6 validated answer in ladder; `pressure_advisor` discard rules |
| CAP-ai-advisor | AC-PG-42 | PASS | `pressure_advisor` + vitest health-page (guide only, nothing applied) |
| CAP-ai-advisor | AC-PG-43 | PASS | `pressure_advisor` (off/no provider/error/timeout → rules); vitest "só regras" |
| CAP-auto-clean | AC-PG-44 | PASS | e2e phase 7: idle node_modules removed as "automático", target of project with fake Play process kept in Revisão; code `autoclean::select/exclusion` |
| CAP-auto-clean | AC-PG-45 | PASS | e2e phase 7 History "automático" + toast "Ver no Histórico"; `executor::run_guarded` re-checks per item |
| CAP-auto-clean | AC-PG-46 | PASS | `cargo test --test pressure_autoclean` 10/10 (waits under pressure, runs on critical disk, background I/O) |
| CAP-auto-clean | AC-PG-47 | PASS | e2e phase 7 second launch with option off: scan ran, history empty |
| CAP-auto-clean | AC-PG-54 | PASS | e2e phase 7 texts on/off; `monitor_crossing` 16/16 |
| CAP-auto-clean | AC-PG-55 | PASS | e2e phase 7 widget → `/history?batch=` filtered; vitest AutoCleanWidget "Nenhuma limpeza automática ainda." |
| CAP-flight-recorder | AC-PG-48 | PASS | e2e phase 1: `pressure-recorder.bin` = 16 + 300×376 bytes, chart `data-points` ≥ 3 |
| CAP-flight-recorder | AC-PG-49 | PASS | e2e phase 5 "Antes da última parada" after killing the app; `pressure_recorder` 10/10 |
| CAP-pressure-settings | AC-PG-50 | PASS | QA walkthrough: "8a5x" → "85", blur shows "A emergência precisa ficar acima do crítico (90%)." with `aria-invalid=true`, Salvar refused ("Corrija os campos marcados.", file unchanged), "Restaurar padrões" → 95, saved 96 lands in `pressure.json` and survives reopen |
| CAP-pressure-settings | AC-PG-51 | PASS | QA walkthrough: "Freio preventivo" switch on by default, off persists after kill + reopen (`get_pressure_settings.preventiveBrake=false`); defaults `preventiveBrake/autoClean/aiAdvisor = true` |
| CAP-pressure-settings | AC-PG-52 | PASS | QA walkthrough: empty → "Digite um executável ou uma pasta.", duplicate → "Esse item já está na lista.", invalid format refused, 4 built-ins with lock and only 1 "Remover", remove asks in modal, item persisted after reopen; tree "Nunca tocar" stores "cargo.exe em …\fake-proj\" |

## Commands executed and results

- `aioson preflight . --agent=qa --feature=resource-pressure-guard`: Gates A–C approved; Gate D pending (expected).
- `aioson prototype:check . --feature=resource-pressure-guard --strict`: ok, 19/19 interactions.
- `aioson ac:test-audit . --feature=resource-pressure-guard --strict`: 54/55 (AC-PG-04 is a measurement, OBS-9d6bc2); oracle 0 tautological / expected-to-fail / disabled.
- `cargo test --test pressure_classify --test pressure_trees --test pressure_ladder --test pressure_emergency --test pressure_notice --test pressure_away --test pressure_advisor --test pressure_autoclean --test pressure_recorder --test pressure_config --test batch_execution --test monitor_crossing --test settings_store`: PASS, 226 tests, exit 0.
- `npx vitest run`: PASS, 24 files / 231 tests, exit 0.
- `npx playwright test tests/e2e/pressure.spec.ts` (Dev's smoke, release binary): PASS, 9/9 incl. real claude and codex CLIs, 6.5 min, exit 0.
- QA walkthrough `.aioson/context/features/resource-pressure-guard/qa/qa-walkthrough.spec.ts` (written by QA, release binary): PASS 2/2, exit 0; output in `qa/qa-walkthrough-output.txt`.
- `aioson rules:check . --changed`: RULES=OK; MED advice `lib.rs run` 71 logic lines, LOW duplicate `GB` helper in fixtures.
- WMI memory comparison (`Win32_OperatingSystem`, `Win32_PerfFormattedData_PerfOS_Memory`): physical 65.3 %, commit 74.0 % at first check → basis of QA-F1.

Final QA return (QA-F1 re-verification, 2026-12-05T18:3xZ):

- `aioson preflight . --agent=qa --feature=resource-pressure-guard`: blocked only on AC-PG-30/31/32 runtime evidence and Gate D (expected before this report).
- `aioson ac:test-audit . --feature=resource-pressure-guard --strict`: 54/55, AC-PG-04 remains a measurement (OBS-9d6bc2, accepted as in the first pass); oracle 0 tautological / expected-to-fail / disabled / snapshot.
- `aioson rules:check . --changed`: RULES=OK (same MED/LOW advice as first pass).
- `npx vitest run`: PASS, 24 files / 236 tests, exit 0. `npx svelte-check --threshold error`: 559 files, 0 errors, 0 warnings.
- Changed files since the first QA (`find -newermt "2026-12-05 03:04"`): only `src/lib/pressure.ts`, `PressureStrip.svelte`, `PressureRuler.svelte`, `src/routes/tray/+page.svelte`, `pressure.test.ts`, `health-page.test.ts`, `home-page.test.ts`, `tests/e2e/pressure.spec.ts` — the packet's suspected paths; release binary (04:04) newer than all of them.
- QA walkthrough `.aioson/context/features/resource-pressure-guard/qa/qa-f1-return.spec.ts` (written by QA, release binary), physical-driven machine state: PASS 1/1, exit 0.
- Same walkthrough with 8 GB committed-but-untouched memory (PowerShell `VirtualAlloc(MEM_COMMIT|MEM_RESERVE)`, released after 100 s) to force commit > physical: PASS 1/1, exit 0.
- `npx playwright test tests/e2e/pressure.spec.ts -g "RG-boot|phase 1 "` (Dev's smoke, release binary): PASS 2/2, exit 0 (regexes `/memória\s*\d+%/`, `/^Memória em \d+%$/` still hold).
- `aioson gate:check . --feature=resource-pressure-guard --gate=D`: PASS (55/55 AC covered, technical verification pass); `gate:approve`: APPROVED.
- `aioson workflow:next . --complete=qa` (default harness timeout): BLOCKED by environment only — `RG-build` hit the 300 s cap mid Rust recompile, and `RG-smoke` phases 2–6 failed their precondition "machine must be above the test critical threshold of 55%" (machine idle at ~39 %). Not a code defect.
- `npm run tauri build`: PASS, exit 0 (binary + NSIS installer, 15:51 -03).
- `aioson harness:check --criteria=RG-smoke --timeout=900000` with 18 GB committed-untouched memory (commit 75–76 %): PASS, 9/9 incl. real claude and codex CLIs, 5.8 min.
- `aioson workflow:next . --complete=qa --expect-feature=resource-pressure-guard --timeout=900000` (same memory hold): harness 4/4 (C1, RG-build 275 s, RG-boot, RG-smoke 343 s); workflow complete. Scope-drift advisory (non-blocking): 3 planned paths untouched, 101 delivered files outside plan rows (shared app scaffold/icons/config of the uncommitted working tree with the sibling feature) — for Planner/owner, not a QA blocker.

## Production-path smoke

- Entry: `src-tauri/target/release/clean-dev.exe` with its own `CLEAN_DEV_DATA_DIR`, fake Play root via `CLEAN_DEV_PLAY_ROOT_PID` (`tests/e2e/fake-play-tree.mjs`), main window "/" → nav "Saúde"
- Trigger: in "Saúde", open "Detalhes de cargo fake-build em fake-proj" → "Encerrar…" → "Cancelar"; "Nunca tocar"; direct IPC `kill_trees`; "Tirar de nunca tocar" → "Encerrar…" → confirm
- Real boundary: Tauri IPC `kill_trees` → `pressure::relief::kill_checked` → `may_pause_or_kill` → `ProcessControl::terminate` (Win32 TerminateProcess with creation-time check)
- State change: protected tree's `cargo.exe` stayed alive after the direct IPC kill (refused "está na sua lista nunca tocar"); after unprotect + confirm, the process pid no longer exists; `audit.jsonl` gained `{"action":"kill","decidedBy":"owner","freedBytes":305037312,…}`; `pressure.json` holds `neverTouch` entries and settings across restart
- Visible result: modal "Encerrar cargo fake-build em fake-proj? … o passo dele vai falhar. O app avisa claude · sessão do fake-proj", disabled "Encerrar…" with reason tooltip, tray popover "memória 75% · normal cpu 55% … Estou saindo…"

QA-F1 return smoke (memory source, AC-PG-30/31/32):

- Entry: `src-tauri/target/release/clean-dev.exe` with its own `CLEAN_DEV_DATA_DIR`, main window "/" (Painel), nav "Saúde", tray popover "/tray"
- Trigger: system memory load changes (natural physical-driven state; then 8 GB committed via `VirtualAlloc` to make commit the higher one) while the owner opens Painel, Saúde and the tray popover
- Real boundary: Tauri IPC `get_pressure_snapshot` → `pressure::sampler` (`GlobalMemoryStatusEx` physical load + commit counters) → `memoryPct = max(physicalPct, commitPct)`
- State change: the app sample switched from phys 38.6 / commit 29.2 (memoryPct 38.6) to phys 40.8 / commit 46.0 (memoryPct 46.0), matching WMI 38.7 / 29 and 41.1 / 46 within 1 pt
- Visible result: strip/ruler/tray read "física (confirmada 29%)" in the first state and "confirmada (física 41%)" in the second; ruler rows "física 13,0 de 31,9 GB · 41%" and "confirmada 24,3 de 52,9 GB · 46%"; meter still "Memória em 46%"

## Prototype fidelity and approved deviations

`prototype:check --strict` ok (19/19 core interactions echoed in the PRD). Dev deviations recorded in the dossier (autoclean_service.rs split, e2e launcher autoClean:false, ProtectedPathsSection text, always-background I/O for the automatic batch, user temp not a tool cache, pending mark drop) do not contradict any AC. Visual telemetry: precision 100→71 and font OS fallback are advisory (font gap pre-exists in the sibling feature).

## Prototype binding resolution

`feature:trace` → `prototype_binding: current`, owner resource-pressure-guard, `.aioson/briefings/resource-pressure-guard/prototype-manifest.md` (its visual measurement is marked stale; strict ownership check passes). No historical prototype used.

## Engineering-control evidence and recovery

- data/recovery (RULE-07): e2e phases 2–5 kill the app with taskkill and reopen; priority, pause and away mode restored from the journal. PASS.
- safety on the owner's machine: e2e checks real `aioson-play.exe` priorities unchanged; QA walkthrough used only the fake tree. PASS.
- compatibility (`pressure.json`, `BatchView.origin` default): `settings_store` 12/12, `batch_execution` 18/18. PASS.
- validation (PID reuse): creation-time check in `control.rs`; `pressure_ladder`/`pressure_emergency`. PASS.
- privacy: redact.rs on screen, AI snapshot and notice; e2e phase 1 page has no secret. PASS.
- external config: hooks installed only under sandboxed agent home; owner `.claude/.codex` files fingerprint unchanged. PASS.
- performance (AC-PG-04): Dev measurement accepted; QA re-measure not run (permission).
- concurrency gate: sibling `c-drive-space-guard` still open with OBS-9d1dfb / OBS-cbf589 — not part of this feature, carried as open observations.

## Regression/security notes

- No Critical/High. No `security-findings-resource-pressure-guard.json`. Destructive paths (kill, pause, auto-clean) re-check target and never-touch at execution time.
- Residual manual evidence owned by the owner (from Dev): Codex hook trust in `/hooks` and Windows-restart away-mode once autostart exists.
