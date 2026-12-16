---
feature: ai-model-selection
verdict: fail
verified_at: 2026-12-12T10:19:20.648Z
production_entry: "src-tauri/target/release/aioson-os-monitor.exe → janela principal → Configurações → Revisão por IA"
---

# QA independente da escolha de modelo e esforço

## Verdict and blocking findings

**Reprovado por uma divergência de informação na reserva.** Dos 17 critérios, 16 passaram. Em duas aberturas do executável, a ajuda da reserva prometeu tentar o Claude Code quando a escolha dele já estava confirmada como indisponível. A ordem de tentativas e a ajuda de pressão excluíram o Claude Code corretamente. O usuário recebe duas respostas diferentes sobre qual modelo poderá analisar seus dados. Não observei chamada indevida.

## Correction packet

### AC-MS-10 — A ajuda promete uma tentativa que a sequência exclui

| AC | Reproduction command | Expected | Observed | Suspected paths |
|---|---|---|---|---|
| AC-MS-10 | `node .aioson/context/features/ai-model-selection/qa-evidence/missing-backup.mjs` | Com reserva ligada, após confirmação de ausência do par, a ajuda deve indicar que uma falha do Codex leva às regras locais até a recuperação ou troca da escolha. | A ajuda diz “Se o Codex falhar, tentar o Claude Code.” O campo mostra indisponibilidade, a prévia tem só Codex e o IPC de pressão informa “Codex, depois só regras”. O teste sai com código 1. | `src/lib/components/AiPreferences.svelte:32-33`, `src/lib/components/AiPreferences.svelte:128-140`, `src/lib/components/AiPreferences.svelte:176-180`, `locales/pt-BR.json`, `locales/en.json`, `src/routes/settings/settings-page.test.ts` |

**Reprodução mínima no Windows.** Usar o release isolado do contrato de execução, com as duas CLIs disponíveis. O comando acima cria um perfil temporário com Codex gpt-6-luna high, reserva ativa e a versão sintética `qa-retired-version` low salva para Claude Code. Abre Configurações e aguarda os dois catálogos completos. Conferir a [captura da contradição](features/ai-model-selection/qa-evidence/backup-missing.png). A gravação de um prazo novo mantém a escolha ausente e a divergência.

**Causa provável e nova verificação.** O filtro de tentativas respeita todos os bloqueios, mas a ajuda só trata `explicitRequired` e cai em `backupOn` quando a reserva recebe `missing`. A ajuda de esforço também atribui a decisão à CLI quando a versão está ausente. Usar o bloqueio da própria reserva para explicar o resultado nos dois idiomas. Conferir modelo ou esforço retirado, retorno, inversão dos provedores e falha temporária, mantendo o par salvo. Repetir o comando e a verificação de configurações. Não há mudança de política de consumo a decidir.

## CAP/AC evidence table

| CAP | AC | Result | Evidence |
|---|---|---|---|
| CAP-MS-catalog | AC-MS-01 | PASS | WebView2, cenário de catálogo e atualização manual, mostrou carregamento, 13 opções Claude e 12 Codex. Sem Codex, apareceu a opção de repetir e o formulário continuou habilitado. O diálogo de controle em `ai_catalog` não enviou prompt e `catalog_process` limitou a espera. |
| CAP-MS-catalog | AC-MS-02 | PASS | `ai_catalog` percorreu duas páginas, deduplicou versões, filtrou ocultos, não texto e persistent e preservou a versão após mudança de apelido. Na janela os identificadores foram únicos. Vitest mostrou marcação como texto. |
| CAP-MS-catalog | AC-MS-03 | PASS | A janela preservou o identificador retirado e ofereceu nova consulta. `ai_catalog` recusou página incompleta, cursor repetido e retorno superado. Vitest diferenciou vazio, acesso, timeout e retorno de esforço sem substituir a escolha. |
| CAP-MS-choice | AC-MS-04 | PASS | No release, inverter principal, desligar e ligar reserva, salvar Sem IA e reiniciar preservou os dois pares. Reativar no rascunho consultou as listas com o arquivo ainda em none. Sair descartou a restauração pendente. |
| CAP-MS-choice | AC-MS-05 | PASS | No catálogo instalado, `claude-haiku-4-5-20251001` desabilitou o esforço, explicou a ausência de níveis e omitiu `--effort` da prévia. Haiku 5.5 permitiu low e gpt-6-luna permitiu high. A ajuda explicou o custo em tempo e tokens. |
| CAP-MS-choice | AC-MS-06 | PASS | A troca de Haiku 5.5 low para o padrão mostrou o aviso e a volta ao modelo específico omitiu esforço. Vitest conservou high ao mudar entre modelos compatíveis. Atualizar no release conservou a escolha. |
| CAP-MS-choice | AC-MS-07 | PASS | Na janela, a recusa de escrita manteve 89 s em disco e em memória e 30 s com os dois pares no rascunho. A repetição e o reinício recuperaram 30 s e ambos os pares. Um esforço inválido oculto foi recusado pelo IPC. Salvar 91 s conservou a versão retirada. |
| CAP-MS-choice | AC-MS-08 | PASS | Arquivo antigo sem aiModels abriu em Codex, reserva ligada e 89 s. A prévia omitiu modelo no Codex e mostrou esforço baixo no Claude. Restaurar exibiu 120 s e descartar recuperou as escolhas. `settings_store` e Vitest verificaram os padrões e a gravação. |
| CAP-MS-choice | AC-MS-09 | PASS | No WebView2, vazio, 29 e 601 marcaram o campo inválido e mantiveram o arquivo anterior. Colar `6.a0-01` resultou em 600. Gravações independentes confirmaram 30 e 600. Vitest conferiu o erro associado. |
| CAP-MS-reserve | AC-MS-10 | FAIL | `node .aioson/context/features/ai-model-selection/qa-evidence/missing-backup.mjs` reproduziu ajuda contraditória com a reserva retirada. Com reserva no padrão e principal explícito, a exigência de escolher um modelo apareceu corretamente. |
| CAP-MS-reserve | AC-MS-11 | PASS | `ai_review` e `pressure_advisor` contaram as tentativas nas duas ordens, inclusive ausência do principal, reserva no padrão, desligada, ausente e explícita. O disco isolado registrou só Codex com reserva implícita. Com dados sintéticos, o limite real de Claude levou ao Codex explícito. |
| CAP-MS-reserve | AC-MS-12 | PASS | No release sem CLIs, salvar o principal no padrão não iniciou análise. Tentar de novo acrescentou Codex e Claude ao registro. Testes nativos confirmaram o par personalizado da reserva e nenhuma tentativa com a chave desligada. |
| CAP-MS-reserve | AC-MS-13 | PASS | `disk_and_pressure_obey_the_same_deadline_and_exact_fallback_when_models_disappear` verificou o mesmo prazo e os pares iniciais após alteração. Os testes de resposta válida, inválida, prazo, cancelamento e retorno tardio encerraram a sequência sem duplicação. |
| CAP-MS-use | AC-MS-14 | PASS | Analisar agora e Tentar de novo no release leram as escolhas distintas e mostraram os motivos de só regras. `selected_model_live_disk_review` enviou um item sintético ao Codex gpt-6-luna high, com uma resposta válida, um item revisado e zero ferramentas. Vitest conferiu a mensagem de troca. |
| CAP-MS-use | AC-MS-15 | PASS | Na Saúde, o mesmo episódio após pelo menos 30 s mostrou só regras, falta do Codex e exigência de modelo na reserva. `selected_model_live_pressure_sequence` confirmou limite de Claude Code e resposta válida de Codex com dados sintéticos. Testes de episódio e cancelamento descartaram retornos após desligamento, emergência e fim do episódio. |
| CAP-MS-use | AC-MS-16 | PASS | Sem IA desabilitou a atualização na reabertura. Testes de Rust comprovaram zero tentativas sem IA, bloqueio de par danificado, preservação na falha transitória, recusa sem repetição no padrão e validação de ferramentas e ações. A edição isolada não registrou análise. |
| CAP-MS-choice | AC-MS-17 | PASS | WebView2 em pt-BR e en, tinta e porcelana, 720, 980, 1280 e 1440 px. Tab chegou ao esforço principal com contorno sólido de 2 px e a transição ficou em 0 s no modo de movimento reduzido. Os rótulos distinguem os pares. A troca de idioma manteve o rascunho e as duas fontes locais carregaram. |

## Commands executed and results

- `aioson context:brief . --agent=qa --mode=executing --feature=ai-model-selection --task="verify ai model selection settings providers persistence models"` e `aioson preflight . --agent=qa --feature=ai-model-selection` confirmaram o pacote. Faltavam relatório e evidência executada no início da sessão.
- `aioson feature:current . --json`, `aioson prototype:check . --feature=ai-model-selection --strict` e `aioson feature:trace . --feature=ai-model-selection --json` confirmaram a feature, 8 interações e 3 promessas em 4 capacidades, sem lacunas de rastreio.
- `aioson ac:test-audit . --feature=ai-model-selection --strict` encontrou referências para 17/17. Os dois casos condicionais destacados foram executados. A asserção da ajuda para reserva ausente faltava na suíte.
- `aioson brain:query . --agent=qa --tags=interaction,forms --min-quality=4 --format=compact` não encontrou critérios adicionais.
- `cargo test --manifest-path src-tauri/Cargo.toml --lib ai::catalog_process` passou em 2 testes. `cargo test --manifest-path src-tauri/Cargo.toml --test ai_catalog --test ai_review --test pressure_advisor --test settings_store` passou em 78, com 3 optativos separados.
- `cargo test --manifest-path src-tauri/Cargo.toml --test ai_review selected_model_live_disk_review -- --ignored --exact --nocapture` e `cargo test --manifest-path src-tauri/Cargo.toml --test pressure_advisor selected_model_live_pressure_sequence -- --ignored --exact --nocapture` passaram. O teste legado com modelos padrão ficou fora da autorização.
- `npm run check` terminou sem erros ou avisos. `npm test -- src/routes/settings src/lib/settings-validation.test.ts src/lib/review.test.ts src/lib/pressure-advisor.test.ts src/lib/components/AppNav.test.ts src/routes/health/health-page.test.ts --maxWorkers=2` passou em 117 testes de 8 arquivos.
- Com `AIOSON_OS_MONITOR_E2E_CDP_PORT=19473`, `npm run e2e -- tests/e2e/ai-model-selection.spec.ts --output=test-results/qa-model-selection` passou em 5 cenários sem saltos. As imagens estão na pasta de saída.
- Com a porta 19474, `node test-results/qa-model-selection/recovery.mjs` comprovou a recuperação na janela e registrou a divergência de ajuda. A reprodução mínima do pacote acima falhou como esperado, com código 1.
- `aioson verify:artifact . --kind=visual --slug=ai-model-selection --advisory --runtime --screenshots` passou com 12 capturas e um aviso de paleta compartilhada. O novo rastreio confirmou `stale: false`.
- `aioson rules:check . --changed` não encontrou HIGH. O aviso MED de tamanho de `run` em `src-tauri/src/lib.rs:497` é consultivo. `git -c core.safecrlf=false diff --check -- src-tauri src locales tests` passou.

## Production-path smoke

- Entry: `src-tauri/target/release/aioson-os-monitor.exe`, janela principal do Tauri 2 em WebView2, perfil e dados isolados pelo lançador `tests/e2e/release-app.ts`. Release existente do contrato com identificador `com.cleandev.app.catalogcheck`, SHA-256 `273940e4fef30fe40a1d2c4a9a17019b5ec77d2d24424a542d22d3cd42f12022`.
- Trigger: abrir Configurações, atualizar os modelos, escolher os dois pares, salvar, reiniciar, abrir a ajuda de pressão e comparar com uma versão de reserva ausente. Em instâncias isoladas sem CLIs, acionar Analisar agora, salvar o padrão, repetir a revisão e observar o episódio elegível em Saúde.
- Real boundary: `list_ai_models` consultou as CLIs instaladas. `get_ai_calls`, `save_settings`, `get_settings` e `get_pressure_settings` cruzaram o IPC do Tauri. A varredura e a conselheira passaram pela seleção Rust e pelos serviços reais.
- State change: os pares e o prazo foram persistidos em `settings.json`. A revisão registrou primeiro Codex e depois Codex e Claude Code na repetição. Na pressão o estado ficou indisponível no mesmo episódio, sem alvos de intervenção.
- Visible result: a ordem mostrou apenas Codex e regras para a reserva ausente, mas o texto associado ao interruptor prometeu tentar Claude Code. A revisão e a conselheira mostraram a causa da operação só com regras quando as CLIs estavam ausentes.

## Prototype fidelity and approved deviations

Vínculo atual de `ai-model-selection` com `.aioson/briefings/ai-model-selection/prototype.html`, `prototype-manifest.md` da mesma pasta e `.aioson/context/identity.md`. Nenhum desvio aprovado. A medição anterior estava desatualizada pelo manifesto. A nova medição e as capturas do app confirmaram a composição e a adaptação da sequência à largura. O alerta estático de fontes não se confirmou no WebView2. O identificador `confirm` apontado pela inspeção global pertence a uma função de componente. O corte do indicador geral de RAM a 980 px já está registrado fora deste escopo. A falha de informação da reserva persiste.

## Engineering-control evidence and recovery

- **Autoridade.** O SHA-256 do PRD coincide com o plano e com a revisão aprovada de Sheldon. Os cinco arquivos de autoridade conferem com o pacote. O relatório aplicado é vinculante. Em `.aioson/briefings/ai-model-selection/refinement-feedback.applied-round1.json`, slug, rodada 1 e hash de origem conferem. O hash aplicado confere com o briefing. F1 aceita uma única opção entre duas, `explicit-backup`. PROM-001 e os fluxos de `settings/store.rs`, `ai/mod.rs` e `pressure/service.rs` preservam essa escolha. PROM-002 cobre esforço e PROM-003 cobre atualização. A alternativa de reserva implícita não foi aprovada.
- **Isolamento.** O catálogo usa mensagens de controle e limite de 20 s. A execução usa argumentos separados, diretório temporário, esquema de retorno e restrições de ferramentas. Os dois casos reais com dados sintéticos registraram zero chamadas de ferramenta.
- **Concorrência.** O estado Rust e o carregador da tela rejeitaram respostas superadas. Página parcial e falha temporária conservaram o último catálogo completo nos testes.
- **Escrita.** Criar um diretório vazio no lugar de `settings.json.tmp` no perfil de teste provocou [acesso negado](features/ai-model-selection/qa-evidence/write-error.png). Retirar apenas esse obstáculo e salvar novamente funcionou sem redigitar. A leitura após reinício confirmou a recuperação.
- **Consumo.** A prévia e a execução usam a mesma seleção nativa. A decisão da reserva e o prazo comum ficaram preservados. A falha está na explicação local do formulário.
- **Acessibilidade e tradução.** Rótulos, foco, redução de movimento, validação do prazo e troca de idioma foram exercitados. O texto incorreto também alimenta a descrição acessível do interruptor.

## Regression and security notes

A inferência real foi medida nos testes nativos autorizados com dados sintéticos. A janela comprova os catálogos reais, a persistência e os motivos de só regras. Não houve resposta direta bem-sucedida do Claude Code nesta conta devido ao limite de uso. A instalação em uso permaneceu aberta. Não executei limpeza, carga artificial ou intervenção em processos do usuário. O contrato completo e a aprovação do Gate D ficam pendentes da correção e da nova QA.
