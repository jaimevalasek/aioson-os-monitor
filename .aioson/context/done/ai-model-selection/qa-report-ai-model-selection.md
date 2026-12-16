---
feature: ai-model-selection
verdict: pass
verified_at: 2026-12-13T00:30:59.507Z
production_entry: "src-tauri/target/release/aioson-os-monitor.exe → janela principal → Configurações → Revisão por IA"
---

# QA final da escolha de modelo e esforço

## Verdict and blocking findings

**Aprovado nos 17 critérios.** A ajuda da reserva, a descrição acessível do interruptor, a ordem de tentativas e a tela de pressão agora concordam. Se o modelo ou o nível escolhido para a reserva estiver indisponível, a falha do principal leva às regras locais. Uma escolha válida restaura a segunda tentativa. Nenhum bloqueio de entrega permanece.

A reprodução que falhava no [relatório anterior](features/ai-model-selection/qa-evidence/before-correction.md) passou no release corrigido. A correção em `AiPreferences.svelte` usa a condição devolvida pelo Rust para o próprio provedor de reserva e omite a explicação de esforço automático se o par não estiver disponível. As mensagens em `locales/pt-BR.json` e `locales/en.json` seguem essa decisão. A política de execução permanece a mesma.

## CAP/AC evidence table

| CAP | AC | Result | Evidence |
|---|---|---|---|
| CAP-MS-catalog | AC-MS-01 | PASS | Em WebView2, reativar a IA no formulário e atualizar exibiu carregamento e 13 modelos Claude e 12 Codex. Sem executável apareceu a ação de repetir, com Salvar habilitado. O teste de diálogo em `ai_catalog` verificou as mensagens de controle sem prompt e `catalog_process` verificou o limite de espera. |
| CAP-MS-catalog | AC-MS-02 | PASS | O teste real conferiu identificadores únicos nas duas listas. `ai_catalog` verificou paginação, deduplicação pelo destino do apelido, versão preservada, ocultos e modalidades. O formulário exibiu marcação como texto e excluiu o modo persistent. |
| CAP-MS-catalog | AC-MS-03 | PASS | O release conservou a versão retirada e ofereceu nova consulta. Os testes de catálogo e formulário distinguiram vazio, falha de acesso e timeout. Página parcial e retorno superado não mudaram o último catálogo. O retorno completo reabilitou o esforço salvo. |
| CAP-MS-choice | AC-MS-04 | PASS | Na janela, inverter provedores e alternar a reserva conservou os pares. Salvar Sem IA, reiniciar e escolher Codex no rascunho recuperou as duas escolhas com o arquivo ainda em none. Sair sem salvar descartou a restauração. |
| CAP-MS-choice | AC-MS-05 | PASS | O release desabilitou o ajuste manual do Haiku 4.5 sem níveis e omitiu --effort na chamada. Haiku 5.5 aceitou low e gpt-6-luna aceitou high. A ajuda informou o possível aumento de tempo e tokens. |
| CAP-MS-choice | AC-MS-06 | PASS | Trocar o Haiku 5.5 low pelo padrão exibiu o aviso. Voltar ao modelo omitiu o esforço antigo e atualizar não apagou a escolha. Vitest manteve high entre modelos compatíveis. |
| CAP-MS-choice | AC-MS-07 | PASS | Com escrita recusada, disco e memória conservaram 89 s e o rascunho conservou 30 s e os dois pares. Salvar novamente e reiniciar recuperou os 30 s. O IPC recusou persistent em campo oculto. Alterar só o prazo preservou a versão ausente. |
| CAP-MS-choice | AC-MS-08 | PASS | O formato anterior abriu com 89 s e reserva ligada, sem modelo forçado no Codex e com esforço baixo no Claude. Restaurar mostrou 120 s antes de salvar. O descarte manteve o arquivo. `settings_store` verificou os padrões e a leitura do arquivo anterior. |
| CAP-MS-choice | AC-MS-09 | PASS | Vazio, 29 e 601 exibiram o erro associado e bloquearam a escrita. Colar 6.a0-01 produziu 600. O release gravou os limites válidos 30 e 600 em perfis isolados. |
| CAP-MS-reserve | AC-MS-10 | PASS | `missing-backup.mjs` mostrou Codex e só regras. `backup-help.mjs` confirmou nos dois idiomas que esforço ausente do Claude e versão ausente do Codex deixam só o principal na prévia e na pressão. A descrição do interruptor correspondeu ao aviso. Após corrigir e salvar, a tela de pressão exibiu as duas tentativas em cada ordem. Vitest verificou o bloqueio após timeout e a recuperação após retorno do par. |
| CAP-MS-reserve | AC-MS-11 | PASS | Disco e conselheira contaram chamadas nas duas ordens em `ai_review` e `pressure_advisor`. Com principal explícito e reserva padrão o registro do disco isolado mostrou apenas Codex. Desligamento ou ausência também impediu uma segunda chamada. Com reserva elegível os testes verificaram seus próprios argumentos. |
| CAP-MS-reserve | AC-MS-12 | PASS | Salvar o principal no padrão não iniciou análise. Tentar de novo acrescentou Codex e Claude ao registro do release sem CLIs. Os testes nativos verificaram a reserva personalizada e nenhuma segunda tentativa com a chave desligada. |
| CAP-MS-reserve | AC-MS-13 | PASS | `disk_and_pressure_obey_the_same_deadline_and_exact_fallback_when_models_disappear` validou prazo único e pares congelados. Resposta válida encerrou a sequência. Cancelamento, expiração e retorno tardio não produziram nova tentativa ou resultado indevido. |
| CAP-MS-use | AC-MS-14 | PASS | Analisar agora e Tentar de novo usaram ordens diferentes após salvar o padrão, com motivo traduzido e resultado legível a 720 px. `ai_review` comparou argumentos executados e prévia e validou novo par na repetição. O teste sintético da primeira QA registrou uma resposta de gpt-6-luna high para um item. |
| CAP-MS-use | AC-MS-15 | PASS | No mesmo episódio crítico sem alvos, Saúde passou de espera a consulta aos 31,152 s e a só regras aos 33,153 s. A mensagem explicou a ausência do Codex e a exigência de modelo na reserva. Rust verificou consulta única, cancelamento ao desligar, emergência e fim do episódio. A primeira QA registrou a troca real para Codex com dados sintéticos. |
| CAP-MS-use | AC-MS-16 | PASS | Sem IA desativou a atualização após reinício. Editar não registrou análise. Rust verificou zero chamadas com IA desligada, rejeição de par corrompido, recusa sem nova tentativa no padrão, preservação em falha temporária e validação de respostas, ferramentas e ações. |
| CAP-MS-choice | AC-MS-17 | PASS | Tab focou o esforço do Codex com contorno sólido de 2 px. A transição ficou em 0 s com movimento reduzido. Os dois temas e idiomas preservaram os campos. Ajuda sem corte a 720 e 1440 px, rótulos distintos e descrição acessível igual ao texto visível. O WebView2 carregou Inter Variable e JetBrains Mono Variable. |

## Commands executed and results

- `node .aioson/context/features/ai-model-selection/qa-evidence/missing-backup.mjs` — PASS (exit code 0). A mesma reprodução antes saía com código 1.
- `node .aioson/context/features/ai-model-selection/qa-evidence/backup-help.mjs` — PASS (exit code 0). Duas ordens, dois idiomas, dois temas e recuperação na tela de pressão.
- `node test-results/qa-model-selection/recovery.mjs` — PASS (exit code 0), porta 19487. Arquivo antigo, recusa real de escrita, nova tentativa, reinício e preservação da versão retirada.
- `cargo test --manifest-path src-tauri/Cargo.toml --lib ai::catalog_process` — PASS (exit code 0), 2 testes.
- `cargo test --manifest-path src-tauri/Cargo.toml --test ai_catalog --test ai_review --test pressure_advisor --test settings_store` — PASS (exit code 0), 78 testes e 3 optativos fora da contagem.
- `npm test -- src/routes/settings src/lib/settings-validation.test.ts src/lib/review.test.ts src/lib/pressure-advisor.test.ts src/lib/components/AppNav.test.ts src/routes/health/health-page.test.ts src/lib/i18n.test.ts --maxWorkers=2` — PASS (exit code 0), 127 testes de 9 arquivos.
- `npm run check` — PASS (exit code 0), nenhum erro ou aviso.
- `npm run e2e -- tests/e2e/ai-model-selection.spec.ts --output=test-results/qa-model-final-19485` — exit code 1 na porta 19485. Catálogo, CLI ausente, preferências e disco passaram. A conselheira ficou em espera por 55 s. A primeira execução não registrou o estado de memória ao longo do episódio e não permite determinar a causa.
- `node node_modules/@playwright/test/cli.js test tests/e2e/ai-model-selection.spec.ts --grep "pressure explains" --output=test-results/qa-episode-19486` — PASS (exit code 0), porta 19486. Mesmo teste e binário, sem alterar prazos ou asserções. [Leituras do episódio](features/ai-model-selection/qa-evidence/episode.json) registradas em paralelo pelo IPC da janela Saúde. O estado permaneceu crítico e as leituras não tiveram erros.
- `aioson prototype:check . --feature=ai-model-selection --strict` — PASS (exit code 0), 8 interações. `aioson feature:trace . --feature=ai-model-selection --json` confirmou três promessas, quatro capacidades e nenhum elo ausente. Medição do protótipo atual.
- `aioson ac:test-audit . --feature=ai-model-selection --strict` — PASS (exit code 0), 17 critérios referenciados. O cenário condicionado pela RAM foi executado. Os optativos de inferência não contam como novos testes desta rodada.
- `aioson rules:check . --changed` — PASS (exit code 0), sem violação de regra. Aviso consultivo de tamanho em `src-tauri/src/lib.rs:497`. `git -c core.safecrlf=false diff --check -- src-tauri src locales tests` — PASS (exit code 0).

## Production-path smoke

- Entry: `src-tauri/target/release/aioson-os-monitor.exe` → janela principal do Tauri 2 em WebView2 → Configurações → Revisão por IA. Release isolado pelo identificador `com.cleandev.app.catalogcheck`, SHA-256 `d5b8584493e1166695cf336d742ece965f584d679bc476058baa2890e824bff6`.
- Trigger: carregar os catálogos reais, conferir o aviso, desligar e ligar a reserva, atualizar modelos, substituir a escolha ausente e salvar. Abrir Configurações de pressão. Reiniciar com a mesma pasta de dados. Em perfis sem CLIs, analisar o projeto sintético, repetir a revisão e observar Saúde.
- Real boundary: o formulário acionou `list_ai_models`, `get_ai_calls`, `save_settings` e `get_pressure_settings` sobre IPC nativo. A seleção Rust alimentou as prévias e os serviços de disco e pressão. A QA consultou `get_settings`, `get_pressure_snapshot` e o arquivo de auditoria do perfil de teste.
- State change: o rascunho recuperou a segunda tentativa antes de salvar. Os pares em uso só mudaram após a gravação em `settings.json`. O registro da revisão passou de uma tentativa para duas ao repetir com o principal no padrão. O episódio de pressão completou a consulta sem alvos de intervenção.
- Visible result: com a reserva indisponível, ambos os idiomas informaram que a falha do principal leva às regras locais. Após salvar a correção manual, a tela de pressão exibiu Codex seguido de Claude Code ou a ordem inversa, terminando em regras. A revisão e a conselheira explicaram o uso de regras quando faltavam as CLIs.

## Prototype fidelity and approved deviations

Vínculo atual de `ai-model-selection` com `.aioson/briefings/ai-model-selection/prototype.html`, manifesto aprovado da mesma pasta e identidade compartilhada. Nenhum desvio aprovado. A seção mantém formulário, ordem de tentativas e oito interações. [Esforço da reserva indisponível em português](features/ai-model-selection/qa-evidence/backup-claude-pt.png) e [modelo da reserva ausente em inglês](features/ai-model-selection/qa-evidence/backup-codex-en.png).

O analisador visual global marcou fontes e diálogo nativo. A janela carregou as duas fontes empacotadas em `src/routes/+layout.svelte`. O nome detectado corresponde à função local `confirm` em `SessionNoticeSection.svelte`. A correção não usa diálogo nativo. O espaçamento global e os avisos de estilo não prejudicaram a seção inspecionada.

## Engineering-control evidence and recovery

- **Origem e decisão.** Os hashes do PRD e das cinco autoridades conferem com a revisão aprovada de Sheldon. O relatório de refinamento aponta para `.aioson/briefings/ai-model-selection/refinement-feedback.applied-round1.json`. Slug, rodada, hash de origem e hash aplicado conferem. F1 aceita uma opção entre duas, `explicit-backup`. PROM-001 conserva essa limitação em `settings/store.rs`, `ai/mod.rs` e `pressure/service.rs`. PROM-002 cobre o esforço e PROM-003 a atualização da lista. A alternativa de reserva implícita ficou fora.
- **Isolamento e concorrência.** O catálogo usa diálogo de controle em pasta temporária. O carregador e o estado nativo descartam respostas superadas. Os testes limitaram espera e paginação e verificaram argumentos separados, parâmetros explícitos, validação de saída e minimização dos dados.
- **Recuperação.** No perfil temporário, um diretório vazio em `settings.json.tmp` bloqueou a escrita. Remover o obstáculo e repetir recuperou a configuração sem redigitar. A falha transitória de consulta após retirada não autorizou o par em Vitest. A troca manual foi exercitada no release.
- **Consumo.** A política usa o mesmo conjunto de tentativas e argumentos na prévia e nos dois fluxos. O prazo é único. Nenhuma reserva sem autorização foi observada. A prova de inferência real com entrada sintética ficou registrada na primeira QA em `selected_model_live_disk_review` e `selected_model_live_pressure_sequence`. Claude Code indicou limite de uso e Codex respondeu como reserva. Não houve prova de sucesso direto do Claude nessa conta. A correção limitou-se à apresentação, às traduções e aos testes. Esta rodada consultou os catálogos instalados sem repetir inferências.

## Regression and security notes

A primeira espera de 55 s da conselheira ficou registrada como risco de repetibilidade. O caso isolado passou com leituras reais, sem pressionar a máquina. Nenhuma limpeza, ação em processo do usuário, instalação ou publicação foi feita. A instância instalada permaneceu aberta.

`aioson feature:diff . --feature=ai-model-selection --json` e `aioson spec:analyze . --feature=ai-model-selection --stage=dev --json` não apontaram caminho planejado faltante. Os itens externos `src/lib/components/AppNav.svelte` (versão no rodapé, 10/12) e `qa-f1-tmp/playwright.config.ts` (05/12) antecedem a funcionalidade de 12/12. Classificação DEFERRED para esta revisão, sem atribuir essas alterações à correção.
