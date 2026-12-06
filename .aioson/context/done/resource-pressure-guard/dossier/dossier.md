---
feature_slug: resource-pressure-guard
schema_version: "1.2"
created_by: dossier-init
created_at: 2026-12-04T07:58:39.552Z
status: active
classification: SMALL
last_updated_by: dossier-init
last_updated_at: 2026-12-04T07:58:39.552Z
---
## Why


**JTBD:** Quando o Play roda vários agentes compilando e testando ao mesmo tempo, principalmente quando deixo o PC implementando sozinho, eu quero que alguém vigie memória, CPU e disco e alivie a pressão dos processos que o Play levantou antes de o Windows travar, **para que as implementações cheguem ao fim sem eu precisar estar na frente do computador e sem perder o trabalho dos agentes.**

Dor atual:
- **Travamento sem aviso.** A memória chega perto de 100%, o Windows começa a paginar sem parar e congela. O dono só percebe quando a máquina já não responde. Sozinho, o PC fica travado até alguém voltar.
- **CPU saturada.** Compilações e testes paralelos ocupam os 16 threads e a interface do Windows (e do próprio Play) fica sem resposta.
- **Culpado difícil de achar.** O Gerenciador de Tarefas mostra "node ×11" e "claude ×7" sem dizer qual agente, projeto ou comando é cada um. São 71 processos sob o Play.
- **Paliativo estático.** `jobs = 4` no Cargo e `memory=6GB` no WSL valem sempre, deixam a máquina subutilizada quando há folga e não cobrem `node`/Playwright nem a soma de vários agentes simultâneos.
- **Ausência sem rede de proteção.** De madrugada não há quem pause um build, mate um processo esquecido ou libere espaço. Uma implementação de horas para no meio por um travamento ou por falta de espaço.

Custo de não agir: horas de implementação autônoma perdidas, reinício forçado com risco de corromper estado (bancos locais, arquivos em escrita) e a necessidade de vigiar a máquina, que é exatamente o que o modo autônomo do Play deveria eliminar.

## What


Direção recomendada: **Opção A** de `solution-options.md`, com reflexos por regras, IA conselheira e modo ausente. Ela bate com R-01 a R-04. As opções B (governador preventivo por job object) e C (fila de trabalhos pesados) ficam visíveis como alternativas ou complementos, e o @product decide o escopo final.

Fluxo proposto:

1. **Medir.** O núcleo Rust lê a cada poucos segundos a carga de memória física, o commit em relação ao limite e o uso total de CPU. Para a árvore do Play também lê RAM, CPU, idade e crescimento por processo. A árvore parte de `aioson-play.exe` e segue os PIDs pais, conferindo o horário de criação para não confundir PIDs reutilizados. Os órfãos do Play são detectados pelo pai morto mais o comando ou a pasta sob `C:\dev`. A leitura é leve e roda no núcleo, não na WebView, para continuar funcionando quando a máquina já está sob pressão.
2. **Classificar.** Os estados são normal, atenção e crítico. Memória: crítico a partir de **90%** (pedido do dono), configurável. CPU: "saturada" só quando o uso fica alto por um tempo contínuo (por exemplo ≥ 90% por 60 s; ver pergunta 2), porque um build pinar a CPU por alguns segundos é normal. Há histerese para não alternar de estado a cada leitura.
3. **Atribuir.** Os processos do Play são agrupados em **árvores de trabalho**: cada filho direto do Play com seus descendentes, nomeado pela pasta do projeto (cwd) e pelo comando (`cargo build`, `playwright test`, `vite`, `claude`). Por árvore o app mostra RAM, CPU, tempo de vida e taxa de crescimento.
4. **Agir em degraus (escada de alívio).** Ver Tema 3. A ordem vai da ação sem perda à destrutiva. Cada ação é registrada e pode ser desfeita quando for reversível. As ações sem perda são revertidas sozinhas quando a pressão some.
5. **Notificar em tempo real.** O ícone da bandeja muda de estado e uma notificação do Windows diz o que está pesando e o que foi feito, com botões "Desfazer" e "Ver detalhes". As notificações são agrupadas por episódio, uma por cruzamento e não uma por leitura.
6. **Aconselhar com IA (R-03).** Se o estado continua crítico depois dos reflexos, ou periodicamente no modo ausente, um retrato dos processos vai para `claude -p` ou `codex exec` em modo somente leitura e sem persistir sessão. O retrato leva só metadados: nomes, árvore, RAM, CPU, idade e comandos com segredos removidos. A IA responde em JSON validado por schema, escolhendo ações de uma lista fechada. O app confere cada ação contra os limites do modo atual (a IA não pode subir de degrau) antes de executar. Sem IA disponível, valem só as regras.
7. **Modo ausente (R-01, R-02).** O dono liga pela bandeja ("Estou saindo", por N horas ou até voltar). Com ele ligado, o app pode pausar por pouco tempo, encerrar órfãos e esquecidos e apagar o lixo regenerável do disco sem confirmação. Ao voltar, o dono vê o **relatório da ausência**: picos, ações tomadas, espaço liberado e o que ficou esperando decisão.
8. **Prevenir (opcional).** Um guia sugere limites globais mais inteligentes (`CARGO_BUILD_JOBS`, workers do Playwright, `.wslconfig`), com o mesmo padrão "guiar, não aplicar" usado para o Docker na `c-drive-space-guard`.

Destaques do `expansion-scout.md` para o @refiner decidir: **gravador de voo** (os últimos N minutos de amostras ficam salvos para explicar um travamento depois de reiniciar), **freio preventivo** (compiladores do Play já nascem em prioridade abaixo do normal, antes de chegar a 90%), **lista "nunca tocar"** de processos e **notificação remota** no celular durante a ausência.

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

_(21 older Agent Trail entries, 2026-12-04 to 2026-12-05, are in [dossier-trail-archive.md](dossier-trail-archive.md); phases they name: 1, 2, 3, 4, 5, 6, 7. Read it for an earlier phase's evidence, verdict or decision.)_

<!-- sha256:ef7634bea0998933e0226b5b2f66e1a617a5f3ebdae85f50de3143e86e5e1f10 -->
**2026-12-05T03:01:14.267Z** | @dev | _Agent Trail_

Phase 6 implemented CAP-ai-advisor (AC-PG-40..43) + AC-PG-51 for the AI switch via src-tauri/src/pressure/advisor.rs (state machine: trigger 30 s after step 1 or episode start, once per episode, own thread, cancel on emergency/switch-off/app exit), pressure/advice.rs (redacted metadata snapshot with short ids, closed ADVICE_SCHEMA, prompt, validation, judge vs mode/step/never-touch/current reading), ladder.rs (Decider::Ai, brake_as/pause_as/kill_stale_as_ai, AI brake released at episode end, step1_at_ms), relief.rs (kill_as), service.rs (follow_advisor + LadderHands, advisor_cancel on exit), reading.rs (view.advisor), history.rs (AiCall/AiCancelled/AiDiscarded/AiProposal), away_report.rs (AI bookkeeping off timeline), settings_service.rs + lib.rs (set_ai_advisor, aiChain), ai/provider.rs (prepare_with_schema, CliRunner::with_schema), ai/mod.rs (failure texts pub); UI: src/lib/pressure.ts (advisor types, Decider ai), src/lib/pressure-advisor.ts (new), ReliefLadder.svelte (advisor block: só regras/analisando/sugerido pela IA/proposta/guia), ConfirmModal isCancelHidden, health page (proposal -> same step modal, guide modal 'Entendi'), settings/pressure toggle 'IA conselheira'; verification: cargo test --test pressure_advisor 17/17, full cargo test green, npm run test 214 green, npm run check 0 errors, clippy clean, npm run tauri build ok; production smoke: release binary + fake Play tree (2 heavy fake builds, test thresholds 50/55/99) with real CLIs via playwright -g 'phase 6': Claude Code answered in 8 s -> proposal 'Pausar cargo fake-build…' + 2 guides; Codex answered in 9 s -> 1-2 guides, 0 actions; aiCall audit rows with tokens; real Play priorities unchanged; deviations: new helper files advice.rs and pressure-advisor.ts (file-size split), ai/mod.rs failure texts made pub, prompt asks AI to name trees not ids (first smoke showed 't2' in UI copy)

<!-- sha256:b595427b8d7bd98a057172d1438d05afbebf1856546e0e9d3ff2c36c415f604d -->
**2026-12-05T03:01:39.306Z** | @dev | _Agent Trail_

Phase 6 closed; next: phase 7. Decisions not on disk: Advisor trigger = 30 s after step 1 acted (rule brake) or after episode start when the brake had no target. Proposals in present mode reuse the step 2/3 modals and commands, so the owner's confirmation is audited as owner; the AI suggestion itself is the aiProposal audit row. Advisor audit rows (aiCall/aiCancelled/aiDiscarded/aiProposal) stay off the absence-report timeline; AI-run actions show there with ' · sugerido pela IA'. Real Codex tends to return guides only (0 actions) on the fake tree; Claude proposed pausing the second fake build. Repo is not rustfmt-clean (pre-existing): do not run cargo fmt wholesale. Real-CLI smoke: npx playwright test tests/e2e/pressure.spec.ts -g 'phase 6' (~1.7 min, one call per CLI).

<!-- sha256:f43240dc3be25334fd5cfa6c6973fedcec44d3e06b9007fd97cfeaf40bc3310c -->
**2026-12-05T03:06:00.564Z** | @dev | _Agent Trail_

Phase 7 preflight: CAP-auto-clean AC-PG-44/45/46/47/54/55, CAP-pressure-settings AC-PG-51 (auto-clean switch); write paths pressure/autoclean.rs (pure RULE-06 selection, gate, process usage), pressure/autoclean_service.rs (app glue, deviation: mirrors away.rs/away_service.rs split), batch/mod.rs (BatchOrigin + ConfirmedBatch::automatic), batch/executor.rs (run_guarded: exclusions re-checked per item), batch/journal.rs (origin survives recovery), batch/service.rs (run_automatic, low I/O), monitor/mod.rs (crossing scan marks pending), monitor/notify.rs (exception text + 'Ver no Histórico'), pressure/service.rs tick, settings_service + lib.rs (set_auto_clean), UI: AutoCleanWidget, +page, history (?batch filter + 'automático'), review/settings texts, settings/pressure switch, away.ts AWAY_CAN; focused check cargo test --test pressure_autoclean --test batch_execution --test monitor_crossing --test scan_rules + vitest; smoke npx playwright test tests/e2e/pressure.spec.ts -g 'phase 7' on release binary (temp scan root, idle node_modules removed, target of project with fake Play process kept, origin automatic in History; off -> nothing removed)

<!-- sha256:df0a31a1fce153ae1e71655e04729d43227861246125469e0440c26878e1fcfb -->
**2026-12-05T03:20:23.820Z** | @dev | _Agent Trail_

Phase 7 in progress (checkpoint): backend done (pressure/autoclean.rs pure gate+selection+guard, pressure/autoclean_service.rs, BatchOrigin + ConfirmedBatch::automatic, executor::run_guarded, journal origin, batch::service::run_automatic with background I/O, monitor crossing marks pending, notify exception text + 'Ver no Histórico', set_auto_clean); UI done (auto-clean.ts texts, AutoCleanWidget, Painel incertos, Histórico ?batch + 'automático', Revisão/Configurações/ProtectedPaths texts, switch on /settings/pressure, AWAY_CAN). cargo test all green incl. pressure_autoclean 10/10, monitor_crossing 16/16; vitest 231/231; svelte-check 0. Safety: e2e launcher now writes autoClean:false unless the test asks (crossing smokes would otherwise delete the owner's real temp/caches); phase 7 e2e sandboxes USERPROFILE/LOCALAPPDATA/APPDATA/CARGO_HOME/RUSTUP_HOME/CODEX_HOME/CLAUDE_CONFIG_DIR/PLAYWRIGHT_BROWSERS_PATH. Pending: release build, e2e phase 7, npm run e2e, harness:check, AC-PG-04 re-measure.

<!-- sha256:3b2bccbf97c4db6ea02dfa4e7f9611d087256bb171a3f88c5b7e9e881d06c55e -->
**2026-12-05T04:22:52.193Z** | @dev | _Agent Trail_

Phase 7 implemented: CAP-auto-clean AC-PG-44/45/46/47/54/55 + CAP-pressure-settings AC-PG-51 (auto-clean switch). Paths: src-tauri/src/pressure/autoclean.rs (pure gate/select/guard/running_tools), pressure/autoclean_service.rs (new; app glue, mirrors away/away_service split), pressure/{mod,reading,service,settings_service}.rs, batch/{mod (BatchOrigin, ConfirmedBatch::automatic), executor (run_guarded), journal (origin), service (run_automatic, background I/O)}.rs, scan/service.rs (enter_background_mode pub(crate)), monitor/{mod (crossing marks pending), notify (exception text, auto-clean toast 'Ver no Histórico' -> /history?batch=)}.rs, history.rs (origin in batch-confirmed audit), lib.rs (set_auto_clean, AutoCleanState); src/lib/auto-clean.ts, batch.fixtures.ts, components/AutoCleanWidget.svelte, routes +page (incertos + widget; Docker widget now span-12), history (?batch filter, 'automático'), review/settings/ProtectedPathsSection texts, settings/pressure switch, away.ts AWAY_CAN, api.ts/pressure.ts types. Tests: src-tauri/tests/pressure_autoclean.rs 10/10, monitor_crossing 16/16 (AC-PG-54 text), full cargo test green, clippy 0 warnings; vitest 231/231 (auto-clean.test, AutoCleanWidget.test, home-page.test, history-page.test, review/settings/pressure-settings page tests); svelte-check 0; rules:check RULES=OK. Production smoke: npx playwright test pressure.spec.ts -g 'phase 7' on release binary 1 passed (22 s): warning above real free space, sandboxed user folders, idle node_modules removed in an 'automático' batch, target of project with fake Play process kept and still in Revisão, toast 'Limpeza automática: … GB liberados … Ver no Histórico' read from wpndatabase, widget -> /history?batch filtered, texts switch on/off, switch persists autoClean:false; second launch with option off: scan ran, nothing removed, history empty. harness:check 4/4 (first run: phase 6 real Claude CLI fell back to 'só regras' once, rerun passed in 49 s; second full harness green). Sibling smoke: 12 passed, 2 skipped, 1 failed = OBS-9d1dfb (unchanged). AC-PG-04 re-measured on final binary: 0.066% avg CPU over 600 s, 16 threads, 34 MB. Deviations: (1) new file pressure/autoclean_service.rs; (2) e2e launcher writes autoClean:false unless a test asks (crossing smokes would otherwise delete the owner's real temp/caches); fake-play-tree gets projectDir and kills a half-started tree; (3) ProtectedPathsSection unprotect text also names the exception (same AC-PG-54 promise); (4) automatic batch uses always-background I/O priority, not only on critical disk; (5) user-temp is not treated as a tool cache; shared caches = pnpm store, cargo registry, Playwright browsers; (6) pending mark drops when C: goes back above the warning before the cleanup runs; (7) clippy redundant-closure fix in autoclean_service.rs after the last release build (equivalent).

<!-- sha256:a7b49dcb519f71112e23dc66dede8e6fb94984361b09e74df7059f167789376f -->
**2026-12-05T06:05:34.862Z** | @qa | _Agent Trail_

QA verdict: FAIL (1 bounded display defect). CAP/AC evidence: 52/55 PASS, AC-PG-30/31/32 FAIL on QA-F1 — memória % = max(física, commit) shown without source; owner saw mismatch with Task Manager (app 75.9 commit vs physical 68.6). Owner decision: keep rule, show driving source + the other value on strip, ruler, tray. Production smoke: release binary via CDP, QA walkthrough (qa/qa-walkthrough.spec.ts) 2/2 — never-touch blocks kill in UI and IPC, kill modal/confirm kills real pid, settings mask/validation/persist; Dev e2e 9/9; cargo 226, vitest 231. Blockers: QA-F1 only.

<!-- sha256:b44d58c334b67e358229ec742e00df84a910908451ffbf1afdd26a980a3f18e6 -->
**2026-12-05T06:17:23.190Z** | @dev | _Agent Trail_

QA-F1 corrected (AC-PG-30/31/32): rule unchanged (memória = max(física, confirmada)); new memorySourceText(sample) in src/lib/pressure.ts -> 'confirmada (física 69%)' / 'física (confirmada 40%)', tie = física. Shown in PressureStrip (strip-memory-source), PressureRuler (memory-source next to state chip; kv rows renamed 'física'/'confirmada' with % each), tray (tray-memory-source under the bar). Meter aria-label and tray '<b>' text unchanged. Tests: pressure.test.ts (3 cases), health-page.test.ts (QA case 68.6/75.9 + tray), home-page.test.ts (strip); one old assertion updated to the new row text '19,8 de 31,9 GB · 62%'. vitest 236/236, svelte-check 0, release rebuilt, e2e RG-boot+phase 1 2/2 with new check: app physical and commit each within 2 pts of PowerShell and the ruler text names the higher one. rules:check RULES=OK. Deviations: none.

<!-- sha256:2ba61be506487568d4883c85e8629271dd56938c869ad098f38b89b5d8e74709 -->
**2026-12-05T19:19:46.941Z** | @qa | _Agent Trail_

QA final return verdict: PASS. QA-F1 re-verified on release binary in both branches (physical-driven 'física (confirmada 29%)' 38.6/29.2; commit-driven 'confirmada (física 41%)' 40.8/46.0 via 8 GB VirtualAlloc commit), strip/ruler/tray within 1 pt of WMI, meter 'Memória em N%' kept; AC-PG-30/31/32 PASS; vitest 236/236, svelte-check 0; Gate D approved; harness 4/4 with --timeout=900000 under 18 GB commit hold (smoke needs >57% memory; default 300 s cap too short for build/smoke). Blockers: none. Closure pending owner: feature:close.

## Revision Requests

_(vazio — populado a partir da Phase 2)_
