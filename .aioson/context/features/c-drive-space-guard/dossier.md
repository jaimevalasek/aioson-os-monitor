---
feature_slug: c-drive-space-guard
schema_version: "1.2"
created_by: dossier-init
created_at: 2026-12-03T20:52:17.513Z
status: active
classification: SMALL
last_updated_by: dossier-init
last_updated_at: 2026-12-03T20:52:17.513Z
---
## Why


**JTBD:** Quando o `C:` vai enchendo por causa de lixo que o meu próprio fluxo de dev gera (build do Cargo, `node_modules`, disco do Docker, caches de pnpm/Playwright, sessões das CLIs de IA, temp), eu quero ser avisado antes de travar e receber uma lista explicada do que pode sair com segurança, **para recuperar dezenas de GB em minutos sem caçar pastas na mão e sem apagar algo que eu precise.**

Dor atual:
- O espaço some sem aviso. O dono só percebe quando o Windows já está sem espaço, e às vezes no meio de um build.
- O maior ocupante (118 GB do Docker) é invisível no Explorer. Ele fica num `.vhdx` que **não encolhe** depois do `docker system prune`, então a limpeza "óbvia" não devolve espaço ao `C:`.
- O que é lixo e o que é valioso fica misturado na mesma árvore. `target` (19,6 GB, regenerável) e `release-artifacts` (3,5 GB, talvez única cópia) estão no mesmo projeto. `.claude\projects` mistura transcrições antigas com a pasta `memory/`.
- Paliativo atual: mover coisas para o `D:` manualmente (feito com o WSL) e apagar na mão, sem saber o custo de regenerar.

Custo de não agir: builds e containers falham por falta de espaço; o Windows fica instável abaixo de poucos GB; e o dono perde tempo de desenvolvimento com faxina manual recorrente.

## What


Direção recomendada: **Opção A** de `solution-options.md` (scanner por regras + IA revisora + fila de confirmação), com a Opção C embutida como fallback sem IA e a Opção D aplicada ao Docker. A escolha bate com D-01 a D-04. O @product decide o escopo final.

Fluxo proposto:

1. **Monitorar.** O app roda na bandeja e lê o espaço livre do `C:` periodicamente. Ícone verde/amarelo/vermelho conforme os limites de aviso (~15 GB) e crítico (5 GB), ambos configuráveis.
2. **Varrer.** Ao cruzar o aviso, ou quando o usuário pede "Analisar agora", um scanner Rust percorre `C:\dev\**` e os locais conhecidos, aplicando um catálogo de regras embutido (ver Tema 2). Cada achado vira um **candidato** com caminho, tamanho, idade, regra, categoria e sinal de "projeto ativo".
3. **Revisar com IA.** Os metadados dos candidatos (nunca o conteúdo dos arquivos) vão para `claude -p` ou `codex exec` em modo somente leitura, com resposta validada por JSON Schema. Por candidato, a IA devolve: risco, explicação em pt-BR, se é regenerável, custo de regenerar e recomendação (apagar / quarentena / manter). Se a IA não estiver disponível ou logada, o app segue só com as regras.
4. **Confirmar.** Na fila de revisão, o usuário vê o total recuperável, filtra por categoria ou risco, ajusta a seleção (projetos ativos e itens protegidos nunca vêm pré-selecionados) e confirma o lote. **Nada é removido sem esse clique.**
5. **Executar.** O app, e não a IA, executa o lote: o regenerável é apagado de vez e o incerto vai para a quarentena no `D:`. Mostra o progresso, as falhas por item (arquivo em uso, acesso negado) e o espaço liberado de fato.
6. **Docker.** Um card próprio mostra o `.vhdx` de 118 GB no `C:` e oferece (a) prune de imagens, build cache, volumes e containers sem uso, seguido de compactação do `.vhdx`, e (b) um guia para mover a imagem de disco para o `D:`, o que resolve a causa.
7. **Lembrar.** Histórico de limpezas, quarentena com restaurar/expirar e lista de caminhos protegidos.

Melhores candidatos do `expansion-scout.md` para o @product pesar: custo de regenerar por candidato; sinal de projeto ativo; proteção de artefatos únicos; diagnóstico de "quem encheu o C:" (Optional V1); detecção de pastas espúrias criadas por bug de caminho (Optional V1).

Alternativas consideradas e não recomendadas para o MVP: IA investigadora livre (Opção B, candidata a V2) e aplicar automaticamente prevenções como `CARGO_TARGET_DIR` no `D:` (V2).

## Code Map

```yaml
files: []
modules: []
patterns: []
```

## Rules & Design-Docs aplicáveis

_(vazio — populado a partir da Phase 2)_

## Agent Trail

_(vazio — populado a partir da Phase 2)_

_(18 older Agent Trail entries, 2026-12-03 to 2026-12-04, are in [dossier-trail-archive.md](dossier-trail-archive.md); phases they name: 1, 2, 3, 4, 5, 6, 7. Read it for an earlier phase's evidence, verdict or decision.)_

<!-- sha256:a571ddf78c295e3a31d0595f37b3aae039a4f7591530eb80c979dd38e6af0e77 -->
**2026-12-04T10:33:23.994Z** | @dev | _Agent Trail_

Phase 5 implemented CAP-settings (AC-44, AC-45, AC-46, AC-56 remove-protected modal) and CAP-monitor (AC-02, AC-03 rules-only) via src-tauri/src/settings/{mod,store,validate,service}.rs, src-tauri/src/monitor/{mod,crossing,notify}.rs, src-tauri/src/scan/{service,protect,mod}.rs, src-tauri/src/{lib,app_state}.rs, src-tauri/Cargo.toml (+tauri-plugin-notification 2.8), src-tauri/tests/{settings_store,monitor_crossing}.rs, src/lib/{api,app-state,settings-validation,settings-validation.test}.ts, src/lib/components/{SettingsField,ScanScopeSection,ProtectedPathsSection}.svelte, src/routes/settings/{+page.svelte,settings-page.test.ts}, src/routes/+page.svelte (scan origin and automatic-analysis copy), tests/e2e/smoke.spec.ts, harness C1 adds settings_store. Verification: cargo test 87 passed + 1 ignored (settings_store 12: ranges, critical >= warning, corrupt file -> defaults + .bak, out-of-range file values -> defaults with warning, version, wildcard/%VAR% patterns; monitor_crossing 15: start below warning, 1 GB re-arm, 6 h spacing, critical with list > 1 h, notification once per crossing, save re-arms, batch-deferred retry, toast text); clippy --all-targets 0; npm run test 65/65 (settings-page 5: masks, inline errors with aria-invalid, save draft, Voltar aos padroes before saving, add/remove protected with Cancelar/Esc/confirm, RULE-14 root refusal); npm run check 0/0; rules:check RULES=OK (only OBS-30e6d0); ac:test-audit covers AC-02/03/44/45/46/56. Production smoke: npm run tauri build (exe + NSIS) then npm run e2e 11 passed + 1 opt-in skip; the settings e2e saves warning above free space on the release binary -> state and tray turn warning in < 5 s, one automatic scan with trigger warning, no second scan over 25 s of 10 s readings, Painel shows 'ao cruzar o aviso', settings.json written with version 1; manual critical smoke on the release binary: saving critical above free space showed one Windows toast 'C: abaixo de 43 GB' with 'Revisar'/'Depois' and 'Nada e apagado sem voce.', clicking 'Revisar' moved the main window from /history to /review with the list ready, toast history stayed at one over 3 more critical readings. Deviations: settings/service.rs and three Svelte section components follow the local service/componentization pattern; scan/protect.rs gained %VAR% and wildcard user patterns (AC-46), wildcard containment is found by the scan probe, so after removing such a pattern the containing item stays protected until the next analysis; capabilities/default.json unchanged (notification is Rust-only); no notification fallback needed, but from target/release the toast shows as Windows PowerShell (the plugin sets the app id only for installed builds); 6 h spacing lives in the process, a fresh process has no list so the start crossing analyzes; roots, protected paths and theme save immediately, form fields on Salvar; root removal without modal (prototype + AC-56 list), protected removal with modal; root example C:\projetos instead of the prototype D:\projetos (RULE-14); Iniciar com o Windows is persisted only (registration is Phase 8); provider call text is the prototype string until Phase 6 confirms the flags.

<!-- sha256:dd1973dc0e728e6fed02e46a9e37f2632e21621d440f2158feaeec8a78c5ad50 -->
**2026-12-04T10:33:45.833Z** | @dev | _Agent Trail_

Phase 5 closed; next: phase 6. Decisions not on disk: tauri-plugin-notification 2.8.1 shows action buttons on Windows only when an on_action handler exists, so monitor::notify::init must run in setup before the first read_now. Windows 11 toast banners are invisible to UI Automation: the critical smoke (session scratchpad only) clicks 'Revisar' by mouse at (1640,986) on the primary monitor after a pixel-diff guard, and ToastNotificationManager.History.GetHistory on the PowerShell AUMID is the oracle for 'sent once' (clear it after tests). npm run tauri build bakes the frontend at its start: a Svelte edit during a build needs a rebuild. Any e2e that launches below the warning now starts a real automatic scan (catalog + roots); tests expecting an idle review keep warning 15 with C: at ~32 GB free. Phase 6 hook points: scan::service::start_with_trigger(app, trigger) is the automatic entry (monitor::react_to_crossing), the AI review should chain after finish_scan for Warning/Critical reports; PROVIDERS call strings in src/routes/settings/+page.svelte must become the real argv; aiProvider/aiFallback/aiTimeoutSecs are already persisted and validated (30-600 s).

<!-- sha256:d271edb6ee3a8dae0c8be9e71d13e67eb9e0a94ea523d8b0fdbe60f2bdaaa6e7 -->
**2026-12-04T10:40:17.985Z** | @dev | _Agent Trail_

Phase 6 preflight: CAP-ai-review/CAP-review/CAP-monitor; AC-14, AC-15, AC-16, AC-17, AC-18, AC-19, AC-53, AC-03; write paths src-tauri/src/ai/{mod,provider,payload,response}.rs, scan/mod.rs, scan/service.rs, monitor/mod.rs, history.rs, app_state.rs, batch/mod.rs, lib.rs, CandidateList/CandidateDetail/BatchSummary.svelte, review + settings pages, api.ts, app-state.ts; CLI flags verified 2026-12-04 (claude 2.1.322: -p --no-session-persistence --output-format json --json-schema --tools '' --strict-mcp-config --safe-mode; codex 0.173.0: exec --ephemeral --sandbox read-only --output-schema --json --ignore-user-config --ignore-rules --disable shell_tool/unified_exec/hooks/plugins/apps...; real probe in empty temp dir: 0 new dirs in .claude/projects, 0 new files in .codex/sessions; Codex stays enabled); focused check cargo test --test ai_review; smoke release binary with real Claude Code + Codex, session folders compared

<!-- sha256:fcedd479e31250c747191b2adedbc93603878427110c0fbdef55da6c9bf96ed5 -->
**2026-12-04T11:06:54.821Z** | @dev | _Agent Trail_

Phase 6 implemented CAP-ai-review (AC-14, AC-15, AC-16, AC-17, AC-18, AC-53), CAP-review AC-19, CAP-monitor AC-03 via src-tauri/src/ai/{mod,payload,provider,response,service}.rs, scan/mod.rs (Candidate.review, ScanReport.ai, demotion in apply_protection), scan/service.rs (every scan, manual or automatic, chains ai::service::start after scan-finished), app_state.rs (apply_ai_review/restart_ai_review on the current or previous report), batch/mod.rs (demoted_by_ai on items), history.rs (AuditEvent::AiReview with tokens/tool calls), lib.rs (retry_ai_review, get_ai_calls), CandidateList/CandidateDetail/BatchSummary.svelte, review + settings + dashboard pages, api.ts, app-state.ts, review.ts, batch.ts. Verification: cargo test --test ai_review 27 passed (+1 ignored real-CLI smoke, run: Claude 6.3 s / Codex 11.3 s, 0 tool calls, 0 sessions); full cargo test green; clippy clean; npm run test 75 passed; npm run check 0 errors; rules:check OK (only the known app_state lock false positive OBS-30e6d0). Production smoke on release binary: e2e 'AC-03 AC-17 crossing the warning...' (PATH without CLIs: automatic scan -> 'Revisão por IA indisponível' 'O Codex não está instalado.' -> 'Tentar de novo' -> 2 audit lines) passed; opt-in CLEAN_DEV_E2E_REAL_AI=1 e2e with real Claude Code (15 items, 12.5 s, 4418 in/1410 out tokens, toolCalls 0) and Codex (15 items, 30.6 s, toolCalls 0), no new entry in .claude/projects or .codex/sessions, no leftover clean-dev-ai temp dir. Deviations (technical): added ai/service.rs (repo pattern scan/batch/quarantine service.rs); Claude argv adds --tools '' --strict-mcp-config --safe-mode --settings disableAllHooks --disable-slash-commands --effort low (no tools/hooks/MCP, keeps 120 s feasible); Codex argv adds --json --ignore-user-config --ignore-rules --skip-git-repo-check -c web_search=disabled and --disable shell_tool/unified_exec/hooks/plugins/apps/browser/computer/image/multi_agent/sleep, so Codex stays enabled; the real exe is resolved behind the npm .cmd shim (never cmd.exe); prompt via stdin; tool-call detection for Claude json = permission_denials + server web search/fetch + subagents (structured output itself uses the CLI's internal tool, num_turns 2); AI answers per group (rule+project) with optional per-item overrides; group over the per-call limit (150 items / 40k chars) sends its largest items and counts the rest (BR-21); demotion to quarantine on items cleaned by command or elevation (pnpm store, windows-temp) becomes keep (still a demotion); keep unselects on arrival; retry_ai_review returns () and the UI follows only ai-review-updated events (fixed a stale-response race found in the release e2e); e2e launchApp now writes aiProvider 'none' unless a test sets it, so older scan tests never call the paid CLI.

<!-- sha256:7394f2447b01d3567d7af70bed2d01ef9c5cd5ef1c1b00e95cad09ad8084e0d6 -->
**2026-12-04T11:09:06.831Z** | @dev | _Agent Trail_

Phase 6 closed; next: phase 7. Decisions not on disk: Claude --output-format json reports structured output through its own internal tool (num_turns 2, stop_reason tool_use): never treat num_turns as a tool call; real tool use shows as permission_denials, server web search/fetch or spawned subagents. Codex 0.173 still has an ~12k-token system prompt even with every tool feature disabled (cost baseline in audit.jsonl kind ai-review). claude/codex on PATH are npm .cmd shims: provider.rs resolves the real exe behind them. Bash heredocs in this tool halve backslashes in Python literals (use Edit for JS/TS strings with paths). e2e launchApp now writes aiProvider 'none' unless a test sets it; the real-CLI e2e is opt-in CLEAN_DEV_E2E_REAL_AI=1 (~1 min, ~0.07 USD Claude). Retry must not apply the command's return value (raced with the event); UI follows only ai-review-updated.

<!-- sha256:03c9b0727520e34cb325c27b86116f26449a61c69ecc2cc4fd4019d3b3641101 -->
**2026-12-04T11:18:19.575Z** | @dev | _Agent Trail_

Phase 7 preflight: CAP-docker AC-38..AC-43 + CAP-review AC-56 (Docker modals); write paths src-tauri/src/docker/{mod,registry,wsl,vhdx,engine,service}.rs, elevated.rs (compact-vhdx), batch/journal.rs (compaction record), scan/locations.rs (discovery reuse), lib.rs, src/routes/docker/+page.svelte, src/lib/components/DockerSteps.svelte, src/lib/docker.ts, src/lib/api.ts; focused check cargo test --test docker_flow + vitest docker page modals; smoke release binary Docker screen read-only, destructive steps (prune/stop/UAC compaction) only with owner authorization

<!-- sha256:a5eb768879dec0aa2fc192d3953f5d16d526003e56f21bc5ba81666b6b2a83d9 -->
**2026-12-04T11:43:49.539Z** | @dev | _Agent Trail_

Phase 7 technical deviations (implementation detail, no product change): added src-tauri/src/docker/service.rs (orchestration + Tauri state, following the module/service.rs pattern of scan/batch/quarantine/ai) and src-tauri/src/docker/registry.rs (advapi32 FFI read of Lxss and the Docker Desktop uninstall key, same FFI pattern as elevated.rs, no new crate); src/lib/docker.ts (+docker.test.ts) holds the stage machine and modal copy; src/routes/docker/docker-page.test.ts covers AC-56 on the three Docker modals; ConfirmModal gained isConfirmDisabled (prune with nothing checked, compaction before 'O PC está na tomada'); scan/locations.rs docker_disk now delegates to docker::vhdx::discover (single discovery: settings-store CustomWslDistroDir, then Lxss docker-desktop BasePath, then default) via Locations.docker_distro_base; elevated request files are per operation (elevated-clean-windows-temp.json / elevated-compact-vhdx.json) so a batch elevation and a compaction never share a file; prune options live inside the confirm modal (AC-39 wording) while step 1 shows the reclaimable summary; 'Abrir o Docker Desktop' launches Docker Desktop.exe (no documented deep link to Settings > Resources > Advanced was found); step 1 and step 3 offer 'Pular esta etapa'/'Pular' so the flow is not forced through prune.

<!-- sha256:918a14e52d9c11b008c3f28fa3e40260a6b7f4746e2c004e046444b0266a21b9 -->
**2026-12-04T11:57:09.967Z** | @dev | _Agent Trail_

Phase 7 implemented CAP-docker AC-38..AC-43 + AC-56 (Docker modals) via src-tauri/src/docker/{mod,registry,wsl,vhdx,engine,service}.rs, elevated.rs (compact-vhdx: revalidated target, Mount-VHD -ReadOnly -NoDriveLetter + Optimize-VHD -Mode Full with path only via env CLEAN_DEV_VHDX, diskpart fallback on mount failure, always detach), batch/journal.rs (docker-compaction.json written before UAC, recovered on start with the elevated result file), scan/locations.rs (shared discovery), lib.rs (6 commands, setup extracted), src/routes/docker/+page.svelte, src/lib/components/DockerSteps.svelte, src/lib/docker.ts, src/routes/+page.svelte (widget with real usage), src/lib/api.ts, ConfirmModal isConfirmDisabled. Verification: cargo test --test docker_flow 23/23 (+1 ignored real probe), full cargo test green, clippy clean, vitest 96/96, svelte-check 0, rules:check only OBS-30e6d0, ac:test-audit AC-38..AC-43 covered, npm run tauri build ok, e2e 'Clean Dev Docker' + 'opens on the Painel' pass on the release binary. Production smoke (read-only, release exe): Docker screen shows 118,3 GB at C:\WSL\DockerDesktopData\disk\docker_data.vhdx (source settings-store), Docker Desktop 4.88.1 update warning, distros with disk locations (docker-desktop on C:), modals open and cancel with Esc/Cancelar leaving task/lastPrune/lastCompaction null. Machine state during the session: Docker Desktop reports running but the engine API returns 500 after ~50 s, so the screen shows 'engine não respondeu'. NOT DONE: real prune, stop, compaction accepting and refusing UAC (needs the owner at the secure desktop; stops 8 running containers and prunes images) and the measured before/after size.

## Revision Requests

_(vazio — populado a partir da Phase 2)_
