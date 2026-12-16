---
slug: task-manager-shortcut
status: done
owner: dev
created_at: 2026-12-09
updated_at: 2026-12-09
classification: MICRO
risk: low
source: direct-user-request
---

# Simple Plan - Task Manager shortcut and heavy-only "fora do Play"

## Scope
In the Health screen's "fora do Play · só informação" block, add a button that opens the Windows Task Manager, and list only the outside groups that are actually heavy (≥ 1 GB).

## Context selected
- context:select (dev, planning): source-code-language-convention, output-brevity, project.context; c-drive-space-guard PRD/plan matched only semantically (unrelated feature, not loaded).
- Existing pattern to follow: `open_docker_desktop` (lib.rs command → service fn → `api.ts` wrapper → page handler with `showToast(String(error), { tone: 'alert' })`); `ShellExecuteExW` FFI already in `src-tauri/src/elevated.rs`.
- Applicable rule/doc: RULE-03 / AC-PG-08 (outside groups are information only: no per-process action). The button opens a Windows tool; it acts on no process, so RULE-03 holds.

## Implementation intelligence
- Framework leverage: Tauri command + `invoke`; Svelte 5 `$derived` for the filter; existing `.btn sm` styles and `#i-*` icon sprite.
- Structure and data boundary: launching stays in Rust (`elevated.rs` owns the shell FFI); the "heavy" filter is presentation, in `src/lib/pressure.ts`, so the backend list still feeds the advisor snapshot and the emergency "outsideTop" unchanged.
- Reuse over custom code: reuse the `ShellExecuteInfo` struct; `taskmgr.exe` asks for elevation, so `Command::spawn` (CreateProcess) can fail with error 740 — ShellExecuteExW with verb `open` handles it like Explorer does.

## Done criteria
- "Abrir Gerenciador de Tarefas" button in the outside block opens Task Manager; a failure shows an alert toast.
- Outside list shows only groups ≥ 1 GB (same threshold as the app's "trabalho pesado", `HEAVY_BYTES`); with none, "Nada pesado fora do Play." stays.
- No per-group action buttons (AC-PG-08 intent kept).

## Useful options considered
- Include now: heavy filter in the frontend (keeps advisor/emergency inputs intact).
- Defer: "+N menores" hint for hidden groups; a configurable threshold.
- Escalate: none.

## Out of scope
- Backend `OUTSIDE_GROUPS` cap, advisor snapshot, emergency message.

## Expected files
- src-tauri/src/elevated.rs (behavior)
- src-tauri/src/lib.rs (behavior: command + registration)
- src/lib/api.ts (behavior)
- src/lib/pressure.ts (behavior)
- src/lib/components/WorkTreeTable.svelte (behavior)
- src/lib/pressure.test.ts (support)
- src/routes/health/health-page.test.ts (support)

## Verification
- npx vitest run src/lib/pressure.test.ts src/routes/health/health-page.test.ts
- npm run check (svelte-check) and cargo check in src-tauri

## Session state
Next step: none — done and verified.

## Notes
- Threshold reuses the Rust `HEAVY_BYTES` (1 GB) value, mirrored in TS.
- Also touched src/lib/styles/pressure.css (support: `.outside-head` row for eyebrow + button) — 8 paths total, within budget.
- Verification (2026-12-09): vitest pressure.test.ts + health-page.test.ts 63/63; svelte-check 0 errors; cargo check ok; temporary cargo test calling `elevated::open_task_manager()` returned Ok and a Taskmgr.exe process started (test file removed). Full Tauri app not relaunched.
