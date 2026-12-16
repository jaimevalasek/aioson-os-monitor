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

_(32 older Agent Trail entries, 2026-12-03 to 2026-12-08, are in [dossier-trail-archive.md](dossier-trail-archive.md); phases they name: 1, 2, 3, 4, 5, 6, 7, 8. Read it for an earlier phase's evidence, verdict or decision.)_

<!-- sha256:915bb437cca760e14e2f9f9ac6e85288e440bd165416663b6971ced1ddff5898 -->
**2026-12-08T20:39:11.154Z** | @dev | _Agent Trail_

AC-48 install/uninstall/reinstall smoke, 2026-12-08, owner authorized. Setup: Aioson OS Monitor_0.1.0_x64-setup.exe built 2026-12-07 17:18, run as current user with /S and no elevation. (1) Install over the 01:52 build: exit 0. The installed exe equals target/release apart from the 3-byte __TAURI_BUNDLE_TYPE marker (NSS vs UNK). The start-menu shortcut exists. Opened with --minimized: windows /, /tray and /alert. get_quarantine read D:\CleanDev\quarantine with 1 item from batch 3c9713d27f742ca4; get_history returned 3c9713d27f742ca4:done. (2) uninstall.exe /S without /DELETEAPPDATA removed the exe, the install dir, the HKCU uninstall key, the shortcut and the HKCU Run entry. %APPDATA%\com.cleandev.app was kept: settings.json, history.jsonl and quarantine-index.json are byte-identical, and audit.jsonl was only appended. D:\CleanDev\quarantine kept 886 files (886 before). (3) Reinstall: exit 0. After opening, the quarantine and history read the same as in (1). The app rewrote the HKCU Run entry on open (BR-23). Final state: one instance started with --minimized, every app window hidden, no CDP port. Backup in the session scratchpad ac48-backup. Result: pass.

<!-- sha256:da7886541f8c2e4eb5295ec0e3bbfde063e7f313376613754138031c06fed482 -->
**2026-12-08T21:12:11.658Z** | @dev | _Agent Trail_

Phase 7 owner smoke on the installed release build, 2026-12-08, owner present. The app was driven through its own Docker screen by clicks over CDP; tour.json was set temporarily so the tour stayed off the screen and was removed afterwards. Step 2 (AC-40): Docker Desktop was closed and Ubuntu was running (only idle login shells). 'Parar o Docker e o WSL' stopped Ubuntu in 44 s; the screen then showed 'nenhuma distro WSL rodando' and step 3 was enabled. Step 3 (AC-41): with the 'O PC está na tomada' box unchecked, confirm was disabled. The UAC prompt was accepted. C:\WSL\DockerDesktopData\disk\docker_data.vhdx went from 127,055,953,920 to 117,257,011,200 bytes (118,3 to 109,2 GB, 'O C: ganhou 9,1 GB') with Optimize-VHD -Mode Full, disk detached, in about 3.4 min. Two more runs after reopening the app were also accepted: 109,2 to 109,2 GB, detached. Audit readings show C: free rising from 16.5 to 35.4 GB right after the first compaction; part of that likely comes from releasing WSL on shutdown. Step 4 (AC-42): 'Reiniciar o Docker' brought the engine up in about 40 s, aioson-marketplace was healthy and docker system df read the images, volumes and cache, so the compacted disk is intact. NOT VERIFIED: a real UAC refusal (AC-41 BR-12, and AC-55 too). The owner agreed to click Não on the third prompt, but it ended accepted. UAC is classic (TypeOfAdminApprovalMode=1, ConsentPromptBehaviorAdmin=5, secure desktop), so every accept needs a click. The refusal path is covered only by docker_flow.rs FakeElevator Refused, by docker-page.test.ts, and by the elevated.rs ERROR_CANCELLED 1223 mapping. Defect found and fixed: with Docker Desktop stopped, the stop modal said 'o engine não respondeu para listá-los'. Fix: src/lib/docker.ts isContainerListKnown (running, stopped and notInstalled are known) used by src/routes/docker/+page.svelte. Tests: docker.test.ts and docker-page.test.ts; the new page test fails without the fix. npm run test 238/238, npm run check 0. The installed build still carries the old text until the next rebuild.

<!-- sha256:5dd71a6161967a58f94012ea6d7cbea1cbe201ce411d3c4a87c64c9ba3e55243 -->
**2026-12-08T21:25:02.678Z** | @dev | _Agent Trail_

AC-41 BR-12 real UAC refusal, 2026-12-08 18:22, owner clicked Não. Driven through the Docker screen of the installed build. Step 1 was skipped. The stop modal listed 'aioson-marketplace' with 'Parar 1 container' and stopped Docker and WSL in 39 s. Compaction was confirmed with the plugged-in box. About 3 s later the screen showed 'Permissão de administrador recusada — Nada foi alterado no disco virtual. O Docker continua parado.' with 'Tentar de novo' and 'Pular'. lastCompaction: status refused, method null, size unchanged at 117,269,594,112 bytes, detached. 'Tentar de novo' reopened the compaction modal (cancelled). 'Pular' marked step 3 as 'Pulada: o disco virtual não foi compactado e o C: não mudou.' and enabled step 4. 'Reiniciar o Docker' brought the engine back with aioson-marketplace healthy. The app was restored as a single --minimized instance with no CDP port, and the temporary tour.json was removed. Phase 7 owner smoke is now complete: prune 12-04, stop, compaction accepted (118.3 to 109.2 GB), compaction refused, restart. A consent.exe watcher was blocked by the antivirus (AMSI) and did not run; the refused status itself is the evidence.

<!-- sha256:d228a6c48ef2de651440076b7052f8097b2d386dbc5e8a689c358de98b9931e7 -->
**2026-12-08T22:01:43.428Z** | @dev | _Agent Trail_

Defect found by RG-smoke 2026-12-08: the e2e 'phase 7 AC-PG-44 ... automático' auto batch also took the REAL C:\Users\jaime\AppData\Local\npm-cache\_cacache and ran npm cache clean --force on the owner's npm cache. That cache is regenerable and the loss was accepted, but the test left its sandbox. Cause: npm run e2e exports npm_config_cache; ExtendedLocations::apply_env reads it; autoCleanSandbox only overrode USERPROFILE and LOCALAPPDATA. Root product issue: RULE-06 of resource-pressure-guard selects every regenerable item and checks running tools only for pnpm, cargo and Playwright (BR-19), so the 10 regenerable Phase 8 rules (browser, editor, package-manager and WebView2 caches...) would leave alone while those programs are open. OWNER DECISION 2026-12-08: the extended rules stay out of automatic cleanup and leave only when confirmed in Review. Fix: catalog_extended::is_extended plus the autoclean::is_eligible exclusion. Test: tests/pressure_autoclean.rs rule_06_regenerable_items_of_the_extended_catalog_never_leave_alone; it fails without the fix. e2e: autoCleanSandbox now also overrides npm_config_cache, YARN_CACHE_FOLDER, PIP_CACHE_DIR, UV_CACHE_DIR, NUGET_*, GOCACHE, GOMODCACHE, GOPATH, COMPOSER_CACHE_DIR and HF_HOME. Production: no automatic batch had run on the owner's app (history holds only manual batch 3c9713d27f742ca4). Full cargo test green, clippy clean.

<!-- sha256:aa06c4a77462e4f59d319f734c5b64d556b60ab664fe43012580cd0a50110930 -->
**2026-12-08T22:40:38.080Z** | @dev | _Agent Trail_

Final harness on the final build (autoclean fix + Docker copy fix), 2026-12-08 19:10-19:30, memory 63.7%: C1 pass, RG-build pass (NSIS 2.67 MiB), RG-boot pass, RG-smoke 27/29. Only the two pressure.spec phase 6 real-CLI advisor tests fail (OBS-d7f612, resource-pressure-guard). Rerun alone: Claude PASSED (answered in 9 s, 1 action, 2 guides, 4675 in / 757 out tokens). Codex got 'só regras' because a real emergency was declared during its ~30 s call (memory 75.8%, ladder exhausted and still rising, Docker running), so the advisor was cancelled by design (aiCancelled audit line). Both are environment-dependent; no product defect. npm run e2e -g AC-PG-44 passes; the real npm cache was not touched again.

<!-- sha256:6e6c909c9af0e6d913ec921d673ec766b792efc86dc3d53db45e15892d4d60e5 -->
**2026-12-08T22:43:41.379Z** | @dev | _Agent Trail_

AC-48 automated part: tests/e2e/smoke.spec.ts 'AC-48 reopening with the data folder the uninstaller keeps resumes the quarantine and the history'. It pins tauri.conf identifier com.cleandev.app, the nsis target and installMode currentUser, so data lives in %APPDATA%\com.cleandev.app, which the NSIS uninstaller keeps without /DELETEAPPDATA. On the release binary it sends an uncertain item to a D: quarantine, kills the app keeping the data dir, reopens with the same data dir, and finds the quarantine row (em 7 dias) and the history batch '1 (0 apagados, 1 quarentena)'. Pass, 47.7 s. Install, uninstall and reinstall themselves remain the manual smoke done earlier today. ac:test-audit --strict: PASS. Final build installed on the owner's machine (setup 19:15), running --minimized, single instance, Run entry present.

<!-- sha256:5dcd8c41f936228da1961f763a6822b9640eb468cfb4c3899b8f6b51964b14ff -->
**2026-12-14T05:49:36.295Z** | @sheldon | _Agent Trail_

Revisão de fechamento aprovada. Apenas a versão do AIOSON alterou o vínculo. Mantidos os 56 critérios, as 32 interações do protótipo e o adiamento de F14. Verificar separadamente o lote manual e a exceção documentada da limpeza automática.

<!-- sha256:8700bc0f6ae96a52f4f5e41610a2a1061baf648de663c88d8025e5161335bcae -->
**2026-12-14T08:11:06.832Z** | @dev | _Agent Trail_

AC-46 corrigido e reproduzido no executável anterior. Esc e Cancelar preservam a raiz. Remover da análise altera somente o JSON. AC-05 passou em uma hora, CPU 0,23% nos primeiros 10 minutos e memória +8,76%. RG-smoke ainda falha na CLI real do Claude Code sem autenticação. Verificação do Windows Temp pendente.

<!-- sha256:1481d6ab75ef5091ebc53a264c5451b2a322ee8bbdf70501854c91836e32a9f0 -->
**2026-12-14T16:43:35.915Z** | @qa | _Agent Trail_

Revalidação QA: binário de release abre no Painel e confirma remoção de raiz sem tocar no arquivo. Recusa simulada passou. Claude Code continua sem autenticação e falta recusa nativa do UAC no Windows Temp. Fechamento segue bloqueado; ver qa-report-c-drive-space-guard.md.

<!-- sha256:d4cf0a67387ecb983e6f4089b32f0110c639c907419d69a56823ddbe73b480e1 -->
**2026-12-15T04:25:32.859Z** | @qa | _Agent Trail_

QA verdict: pass (15/12/2026). CAP/AC: 56/56 PASS; AC-16 com Claude Code e Codex reais sem sessão persistida; AC-55 com recusa real do UAC no executável de release (só Windows Temp recusado, lote seguiu, Histórico com os dois). Contrato completo verde às 01:41 e 03:55 UTC; validação independente nota 1; Gate D aprovado. Ressalva: a suíte e2e compartilhada reprova sob CPU saturada (OBS-bca8c7).

## Revision Requests

_(vazio — populado a partir da Phase 2)_
