<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" alt="Aioson OS Monitor icon" />
</p>

<h1 align="center">Aioson OS Monitor</h1>

<p align="center">
  <em>A quiet guardian for Windows developer machines: it keeps <code>C:</code> from filling up and memory from freezing the PC.</em>
</p>

<p align="center">
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%2011-0B0A08?style=flat-square" />
  <img alt="Tauri 2" src="https://img.shields.io/badge/Tauri-2-0B0A08?style=flat-square" />
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024-0B0A08?style=flat-square" />
  <img alt="Svelte" src="https://img.shields.io/badge/Svelte-5-0B0A08?style=flat-square" />
  <img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-0B0A08?style=flat-square" />
</p>

<p align="center">
  <img src="docs/images/dashboard.png" width="900" alt="Aioson OS Monitor dashboard: free space on C: with warning and critical bands, live memory and CPU pressure, uncertain items awaiting review and the auto-clean widget" />
</p>
<p align="center"><sub>The dashboard: free space on <code>C:</code> against the warning and critical bands, live memory and CPU pressure, and what still needs your review. The UI speaks Brazilian Portuguese and English.</sub></p>

<p align="center">
  <img src="docs/images/dashboard-details.png" width="900" alt="Lower half of the dashboard: the Docker virtual disk as the biggest space consumer with recoverable space, the largest sources on C: ranked by size, the D: quarantine and the last cleanup" />
</p>
<p align="center"><sub>Further down: the biggest space consumer (Docker's <code>docker_data.vhdx</code>) with how much is recoverable, the largest sources on <code>C:</code> with protected ones locked, the <code>D:</code> quarantine and the last cleanup.</sub></p>

---

## Why it exists

A modern dev box runs Rust builds, `node_modules` by the dozen, Docker Desktop, WSL and several AI coding agents at once. Two things go wrong, usually when nobody is looking:

- **The disk fills up silently.** Cargo `target/` folders, package caches, agent transcripts and, above all, Docker's `docker_data.vhdx`, which never shrinks after a prune. Builds start failing, and cleaning up by hand is risky.
- **Memory hits the ceiling.** A few parallel agents compiling and testing push RAM past 95% and Windows locks up, often while you are away from the keyboard.

Aioson OS Monitor sits in the tray, watches both, and steps in. **Nothing is ever deleted without your confirmation**, apart from two cases you can turn off.

## What it does

### 🗄️ Disk guard

| | |
|---|---|
| **Watch** | Checks free space on `C:` every 60 s. Warning below **15 GB**, critical below **5 GB** (both configurable), with a native notification and a tray icon that changes color. |
| **Scan** | Crossing the warning line triggers an analysis (at most every 6 h), or click *Analyze now*. About 30 built-in rules cover Cargo `target`, `node_modules`, build outputs, npm / pnpm / yarn / pip / uv / NuGet / Go / Composer caches, Playwright browsers, browser and VS Code caches, old temp files, old agent sessions and more. |
| **Classify** | Every item is *regenerable*, *uncertain* or *protected*. Tools with an official clean command (`cargo clean`, `npm cache clean`, …) are cleaned through that command, not by deleting their folders. |
| **AI review** *(optional)* | Your own **Claude Code** or **Codex** CLI reviews the list. It sees only metadata (path, size, age, rule, last-commit date) and never file contents. It runs in an empty folder with no tools, no hooks and no saved session. It can only make a decision *safer*, never riskier, and it never runs anything. |
| **Review & confirm** | A review queue with filters and search. Nothing in a project you touched in the last 14 days is pre-selected. Confirmed batches re-check every item just before acting, report failures per item, can be cancelled, and resume after a crash. |
| **Quarantine** | Uncertain items can be copied to `D:`, verified, and only then removed from `C:`. You can restore them, and they expire after 7 days. |
| **Docker** | A guided flow: prune, stop Docker with your confirmation, compact the `vhdx` with admin rights, restart. |
| **History** | Every batch, with what was removed, what was skipped and which rule applied, plus an audit log. |

### 🧠 Pressure guard

| | |
|---|---|
| **Sample** | Physical memory, commit charge and CPU every 2 s, even with the window closed. |
| **Classify** | *Attention* ≥ 80% memory, *critical* ≥ 90%, *emergency* ≥ 95% for 10 s. CPU is *saturated* at ≥ 90% for 60 s and an *emergency* at ≥ 98% for 5 min. A 5-point gap between entering and leaving each state stops it from flickering. |
| **Understand** | Groups processes into **work trees** (command → project → agent session) and spots orphans, forgotten dev servers and duplicate builds. It only acts on work started by the AIOSON Play IDE. Everything else is shown, never touched. |
| **Relieve** | Escalates step by step: lower priority with Efficiency mode (reversible), then pause the newest heavy job, then stop orphans and duplicates. |
| **Emergency** | A 15-second countdown you can cancel before the culprit is stopped. In a CPU emergency, a 50% CPU cap comes first. At most 3 stops per episode, 30 s apart. |
| **Away mode** | For 2, 4 or 8 h, or until you're back, the guard acts on its own and leaves a report of what happened. |
| **Session notice** | With your consent, installs Claude Code and Codex hooks so the agent session learns *what* was stopped and *why*. |
| **AI advisor** *(optional)* | One call per episode. It picks from a fixed list of actions, and the app validates each choice before doing anything. |
| **Never-touch** | Processes you list are never paused or stopped. The `claude` and `codex` CLIs themselves are never stopped either, only the work running under them. |

## Safety principles

- **Confirmation first.** Removal happens only after you confirm in the app's own dialog. The two exceptions are quarantine expiry, which is stated when you confirm, and *auto-clean* of unused regenerable items when the disk crosses the warning line. Auto-clean is on by default and can be turned off.
- **Always protected:** Claude Code `memory/`, CLI credentials and configs (`auth.json`, `config.toml`, `settings.json`), `*.sqlite` files in use, `.git`, `release-artifacts`, and any path you add. A folder that *contains* any of these is protected too.
- **Links are never followed.** Removing a symlink or junction removes only the link, never its target.
- **System areas are off-limits:** `WinSxS`, `C:\Windows\Installer`, `Package Cache`, MSIX `LocalCache` and WSL disk files.
- **Secrets are redacted.** Tokens, keys and credentials in URLs found in command lines appear as `•••` on screen, in logs, in AI requests and in session notices.
- **Least privilege.** The app runs as a normal user and asks for UAC only for `C:\Windows\Temp`, the Windows Update download cache and Docker disk compaction.
- **Local by design.** No accounts, no telemetry. The only data that leaves the machine is what the AI features send through *your* AI CLI (listed in the [code signing policy](#code-signing-policy)). This is on by default when Claude Code or Codex is installed, and you can turn it off in **Settings → AI review**.

## Screens

**Dashboard** · **Review** · **Batch** · **Quarantine** · **History** · **Docker** · **Health** (live pressure, work trees, relief steps) · **Away report** · **Settings** · **Pressure settings**. There are also two small windows: a **tray popup** and an always-on-top **emergency alert**.

## Languages

The whole app speaks **Brazilian Portuguese** and **English**: screens, tray popup and menu, window titles, Windows notifications, backend messages, session notices and AI explanations. On first run it follows the Windows display language, and falls back to English when Windows uses a language the app doesn't have. **Settings › Language** switches every window live, and the choice is kept across restarts. Numbers, dates and times follow the chosen language.

All text lives in one file per language under [`locales/`](locales), shared by the UI and the Rust backend. To add a language:

1. Copy `locales/pt-BR.json` to `locales/<tag>.json`, named with the language's BCP 47 tag (for example `es.json` or `fr-CA.json`).
2. Set `_meta.name` to the language's own name (`"Español"`). The **Language** control shows that name.
3. Translate only the values. Keep every key and every `{placeholder}`, and keep both `one` / `other` forms of plurals.
4. Build the app (`npm run tauri build`). The build stops and names the file and key when a key is missing or extra, a placeholder differs from `pt-BR.json`, or the JSON is invalid.

No code changes are needed: the new language shows up in Settings, is picked automatically when Windows uses it, and the AI is asked to answer in it.

## Getting started

**Requirements:** Windows 11 (with WebView2, which is built in), Node.js 20.19+ (or 22.12+) and Rust 1.85+ (edition 2024).

```bash
npm install
npm run tauri dev       # run in development (Vite on :1420)
npm run tauri build     # release build + per-user NSIS installer
```

### Tests

```bash
npm test                                   # unit tests (Vitest)
npm run check                              # type checks (svelte-check)
cargo test --manifest-path src-tauri/Cargo.toml   # Rust unit & integration tests
npm run e2e                                # end-to-end against the release binary
```

The end-to-end suite drives `src-tauri/target/release/aioson-os-monitor.exe` through WebView2 remote debugging, so run `npm run tauri build` first. Tests that touch real AI CLIs or scan the real `C:\dev` only run when you opt in with `AIOSON_OS_MONITOR_E2E_REAL_AI=1` or `AIOSON_OS_MONITOR_E2E_REAL_SCAN=1`.

## Project layout

```text
locales/             one JSON file per UI language (pt-BR, en)
src/                 SvelteKit UI (routes, components, stores, unit tests)
src-tauri/src/
  monitor/           free-space polling, tray, notifications
  scan/              rules, walker, classification
  ai/                Claude Code / Codex review (metadata-only, sandboxed)
  batch/             confirmed batches: revalidation, execution, journal
  quarantine/        copy → verify → remove, restore, expiry
  docker/            prune, WSL control, vhdx compaction
  pressure/          sampler, states, work trees, relief steps, emergency,
                     away mode, session notices, advisor, auto-clean
  i18n/              language catalog, active language, number and date formats
  elevated.rs        narrowly scoped UAC operations
src-tauri/tests/     Rust integration tests
tests/e2e/           Playwright end-to-end tests
.aioson/             product specs, plans and QA trail (built with AIOSON agents)
```

## Scope & limitations

This is a **personal tool, shaped around one Windows developer workflow** (AIOSON Play, Claude Code, Codex, Docker Desktop, WSL), and shared in case it helps others.

- Windows only. Builds aren't code-signed and there's no auto-update.
- No custom cleanup rules yet, no cleaning inside WSL distros, and no automatic relocation of the Docker disk (a guide is provided instead).
- The pressure guard acts only on work launched from AIOSON Play. It doesn't touch Chrome, VS Code, WSL or Docker, and it doesn't change global limits such as `CARGO_BUILD_JOBS` or `.wslconfig`.

## Code signing policy

Current releases are **not** code-signed yet. We have applied for free code signing provided by [SignPath.io](https://about.signpath.io), with a certificate by [SignPath Foundation](https://signpath.org). This section will say so once signed releases are available.

- **Committer, reviewer and approver:** [Jaime Marcelo Valasek](https://github.com/jaimevalasek)
- **Builds:** signed releases will be built from this repository by [GitHub Actions](.github/workflows/release.yml), and each signing request will be approved by hand.
- **Privacy:** the app has no accounts, telemetry or server of its own. When Claude Code or Codex is installed, it sends item metadata (such as path, size, age and rule) and, under memory or CPU pressure, process information with secrets redacted, to the AI service behind that CLI. Questions you type in *Ask the Monitor* are sent too. This is on by default. To stop it, choose *No AI* in **Settings**. The [Anthropic](https://www.anthropic.com/legal/privacy) or [OpenAI](https://openai.com/policies/privacy-policy/) privacy policy applies to that data.
- **System changes:** the app starts with Windows by default (**Settings → Start with Windows**), and can be removed in *Windows Settings → Apps*.

## License

[MIT](LICENSE) © 2026 Jaime Marcelo Valasek
