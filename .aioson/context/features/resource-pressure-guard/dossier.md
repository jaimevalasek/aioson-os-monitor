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

<!-- sha256:0763f6dfb8cc3643415fc31967d31cae55234f15e9910c2a587fc0e21c3961af -->
**2026-12-04T07:58:39.573Z** | @briefing | _Agent Trail_

Briefing created: 7 themes, 12 risks, 14 open questions (R-01..R-04 resolved); review decision_required

<!-- sha256:5fc35837d30c48bea625228e3812389db0468ec2678449ff2d935966c8f20b4f -->
**2026-12-04T17:05:21.902Z** | @product | _Agent Trail_

PRD: .aioson/context/prd-resource-pressure-guard.md (MEDIUM, 12 CAP, 53 AC). Selected outcome: forma A (reflexos por regras + IA conselheira + modo ausente) com escada de 4 degraus, emergência nos dois modos (15 s com o dono presente), limpeza automática do regenerável nos dois modos, gravador de voo. Pergunta 15 resolvida: hooks de usuário do Claude Code (PostToolUseFailure) e Codex (PostToolUse) instalados com confirmação (researchs/agent-session-notice-hooks-2026). Deferred/cut: celular (F4), temperatura (PROM-016), guia de limites globais (Q12), integração com o Play, ação fora do Play. Spike antes do @planner fechar fases: pausa x agentes, Kaspersky, EcoQoS, evento do hook, calibração de CPU. Limpeza automática sequenciada depois de c-drive-space-guard fechar.

<!-- sha256:97e1a224e2e61c9b9913c139ec1bd26e635c15d8e11d73d08a890e80188d31da -->
**2026-12-04T17:26:48.503Z** | @sheldon | _Agent Trail_

PRD enriched in place (sheldon_review: approved, review sheldon-aa316503f906d3f1 PASS). Independent adversarial read (fresh reviewer) found 20 defects; all repaired: work-tree definition (CLI is its own tree), emergency safety (recheck PID+creation at execution, 30 s settle, max 3 kills/episode, heavy-only culprit, no retarget on refusal), Play-orphan attribution (seen before as descendant), shared caches excluded from auto-clean while tool runs, Definitions table (memory=max(load,commit), entry/exit per state, episode, exhausted ladder, culprit, runaway excluding compilers), AI stale-data recheck + cancel on emergency, no re-pause per episode, CPU cap recovery, auto-clean selection after AI review (no demoted items), separate auto-batch path + copy changes vs sibling AC-24 (AC-PG-54), Painel widgets (AC-PG-55), start-with-Windows dependency on sibling AC-49, undo to preventive level, preview.json excluded, read-failure states per prototype, silent hooks + pending state, confirmation modals (RULE-15), English routes. Added RULE-13..15, BR-19..27, AC-PG-54..55. Opportunity disposition: auto-enable away mode on idle kept deferred (changes owner authority R-04/F1). Remaining risks: spike calibration of fixed defaults, Kaspersky, job-object cap reversibility, sibling last-minute changes.

<!-- sha256:f4331a2d50be05dd404447f9010f6c447efcaaa13f642fee7ae6dadff3782e32 -->
**2026-12-04T17:42:45.479Z** | @planner | _Code Map_

Plan: .aioson/context/implementation-plan-resource-pressure-guard.md (7 phases, 76 files, execution: single, runtime_contract: required). Production entry: src-tauri/src/main.rs -> clean_dev_lib::run() (src-tauri/src/lib.rs setup + spawn loops); release binary src-tauri/target/release/clean-dev.exe; e2e via Playwright CDP (tests/e2e/pressure.spec.ts). New module src-tauri/src/pressure/ (sampler, classify, processes, trees, redact, recorder, control, ladder, journal, alerts, config, emergency, notice, away, advisor, autoclean, service); one new crate sysinfo; Win32 actions by hand FFI like monitor/disk.rs. Reused: batch journal pattern, history audit, notify actions, tray, ai/provider.rs, ConfirmModal. Precondition: c-drive-space-guard done before Phase 1 (shared files). Test seams: CLEAN_DEV_PLAY_ROOT_PID, CLEAN_DEV_AGENT_HOME, CLEAN_DEV_DATA_DIR. Spikes inside phases 2 (Win32/Kaspersky/EcoQoS/CPU calibration), 3 (agent pause -> AUTO_PAUSE_WHEN_AWAY), 4 (hook event). Phases: 1 Saude+arvores; 2 freio+config; 3 pausa/encerrar; 4 emergencia+aviso sessao; 5 modo ausente; 6 IA; 7 limpeza automatica + regressao.

<!-- sha256:0008f592494d3c2beffdcbba330e5283672dd9bea6facd2e764dcd886aa301aa -->
**2026-12-04T18:17:34.053Z** | @sheldon | _Agent Trail_

Re-seal after aioson update 1.88.1 rewrote project.context.md (only authority changed); PRD unchanged (87a76e7c); sources/prd/prototype checks clean; new PASS sheldon-35939c1e; opportunity disposition: none new; REVIEW-SHELDON-012 (owner dev): owner chose to start this feature before c-drive-space-guard reaches done — dev records the sequencing deviation; remaining risks: edit conflict if the sibling session resumes concurrently

## Revision Requests

_(vazio — populado a partir da Phase 2)_
