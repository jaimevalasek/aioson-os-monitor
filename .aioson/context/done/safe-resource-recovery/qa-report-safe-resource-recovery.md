---
feature: safe-resource-recovery
verdict: pass
verified_at: 2026-12-14T19:22:50Z
production_entry: "src-tauri/target/release/aioson-os-monitor.exe (SHA-256 6CCF6EB11E56838453018FB221E552B60B450CE4F55D7683B753E80800CE8A5C, identificador isolado com.cleandev.app.recoverycheck), janela principal no WebView2: Painel, Saúde, Revisão, Configurações, Histórico e Quarentena"
---

# QA da recuperação segura de recursos

## Verdict and blocking findings

Aprovado. Nenhum achado bloqueante.

A reprovação anterior de AC-SR-05 veio de interferência do ambiente. Não houve defeito do produto. Reproduzi a causa de forma independente:

- Uma amostra `cargo.exe` iniciada no terminal do QA, que descende do AIOSON Play real, foi freada para `BelowNormal` em 1 s pela instância instalada do Monitor.
- O diário da instância instalada registrou `preventiveOn` decidido pela regra, com a memória em 44,7%. Esse freio muda só a prioridade e não liga o EcoQoS, exatamente o padrão da falha anterior.
- Com a árvore de teste fora da árvore do Play, o cenário de reabertura passou em 3 de 3 rodadas na release. A instância instalada não registrou nenhuma ação de pressão durante o ensaio.

Os 21 critérios que estavam pendentes foram observados no executável:

- **Conversa:** uma CLI substituta registra argumentos e prompt de cada chamada, e houve uma sessão real com Codex e Claude Code autenticados.
- **Pressão:** carga incompressível e limiares relativos à memória da máquina.
- **Descoberta:** junção, pasta negada e arquivo com hard link.

Os critérios já aprovados foram revalidados nas suítes. A devolução cooperativa foi repetida no Windows.

Ressalvas não bloqueantes:

- **OBS-774a5f:** se o backend repetir um local não lido, o `each` com chave da Revisão lança `each_key_duplicate` e a tela fica em "Varrendo o C: 100%". A repetição só ocorre quando `ProgramFiles` e `ProgramFiles(x86)` apontam para a mesma pasta. Isso acontece no `scanProfile` dos e2e, mas não com o Monitor de 64 bits no Windows real, onde as pastas são distintas. Reprodução em `test-results/qa-recheck-20261214/stuck-scan.qa.ts`.
- **Medição da máquina inteira:** na primeira repetição do ensaio cooperativo, o braço de controle ganhou +1,36 GB aos 60 s por atividade fora do alcance (−0,45 GB nesses processos, mais caches), enquanto o grupo elegível do controle ficou em 1.641 MB. A segunda repetição passou com folga. A queda atribuível ao trabalho (1.641 MB para 21 MB) se repetiu nas duas.
- **Alcance da devolução:** a devolução cooperativa só chega a trabalhos `python.exe` com Pillow 12.3.0 que adotam `integrations/pillow_idle.py`, conforme `integrations/README.md`. Atende à exigência de ao menos um consumidor real. Na rotina atual, os freios continuam sendo o principal alívio para os demais trabalhos.

## CAP/AC evidence table

Roteiros independentes do QA em `test-results/qa-recheck-20261214/*.qa.ts`. Eles dirigem a release pelo CDP do WebView2, e a evidência fica em `test-results/qa-recheck-20261214/evidence`.

| CAP | AC | Result | Evidence |
|---|---|---|---|
| CAP-relief | AC-SR-01 | PASS | `pressure.qa.ts` P1, limiares 56/63: a memória entrou em atenção às 19:12:14 (56,35%) e subiu até 58,93% em 31 s. O episódio `rising` mostrou "Freio antecipado em cargo fake-build" e "Pressão em alta por 30 s". O Windows leu `BelowNormal` com EcoQoS só no trabalho elegível de maior memória. Fronteiras de tempo, lacuna e pico isolado verificadas por `pressure_recovery`. |
| CAP-relief | AC-SR-02 | PASS | `resource-recovery.spec.ts` (Pillow 12.3.0 real), segunda e última repetição: controle −23 MB e +7 MB, devolução +1,59 GB e +1,24 GB aos 60 s. O grupo elegível caiu de 1.641 MB para 21 MB. O cache foi de 103 blocos para 0, com o mesmo hash da miniatura, e o trabalho fez um novo redimensionamento. |
| CAP-relief | AC-SR-03 | PASS | O braço de controle registrou `unsupported` sem ação mais invasiva. `protected.qa.ts`: trabalhador disposto marcado como `Nunca tocar` (python.exe) não recebeu pedido (cache mantido em 103 blocos), e Saúde mostrou "Sem alvo permitido no alcance do Monitor." com 1,7 GB em Protegidos. Reuso de PID e repetições por oscilação verificados por `pressure_ladder`. |
| CAP-relief | AC-SR-04 | PASS | RG-boot do contrato: cancelar manteve o valor, `extraRelief` persistiu na reabertura e `legacy_disabled_brake_stays_disabled_after_upgrade` passou. Suíte `pressure_recovery` 0 falhas. |
| CAP-relief | AC-SR-05 | PASS | `pressure.spec.ts` "a killed app gives the priority back on reopen", com `--repeat-each=3`: 3/3, `original: normal` no diário, `Normal` sem EcoQoS após reabrir e `restoredOnStart`. Instalada: 0 ações no período. P2: a emergência mostrou "Consulta suspensa durante a emergência de memória.", encerrou a CLI em curso, bloqueou novo envio e, ao sair, a pergunta foi respondida. P1: monitoramento e episódio seguiram com a janela na bandeja. |
| CAP-episode | AC-SR-06 | PASS | Saúde exibiu antes, primeira e após 60 s, com RAM usada e disponível, commit e grupos (Elegíveis, Protegidos, Fora do alcance), além da variação fora do alcance. `control.json` e `release.json` em `test-results/qa-recheck-20261214/cooperative-2`. |
| CAP-episode | AC-SR-07 | PASS | P1: ao ocultar na bandeja (WM_CLOSE) e reabrir pela segunda instância, o mesmo episódio continuou com "Freio antecipado". Sem alvo: "Sem alvo permitido no alcance do Monitor." com leituras e "Aguardando leitura". Lacuna e leitura parcial verificadas por `pressure_recovery` e `recovery-episode.test.ts`. |
| CAP-discovery | AC-SR-08 | PASS | Executável: os três achados (npm, Rustup, Firefox) apareceram na rodada anterior. Nesta rodada, `discovery.qa.ts` encontrou o log npm antigo, e `residue_scan` cobriu o corte inclusivo e as datas inválidas e futuras. |
| CAP-discovery | AC-SR-09 | PASS | `discovery.qa.ts` com pastas de programas reais: Firefox redirecionado por junção não foi seguido, `.rustup\downloads` negada ficou fora e o log npm em hard link com um `node_modules` não foi listado duas vezes. Documento antigo e binário instalado ficaram fora e os caminhos são únicos. A faixa mostrou "2 locais não lidos" com motivo, e a lista seguiu nas demais áreas. Distinção vazio e incompleto verificada por `review-page.test.ts`. |
| CAP-discovery | AC-SR-10 | PASS | Achados novos chegaram desmarcados no executável (`aria-checked=false`). `pressure_autoclean` e `residue_scan` passaram no automático ligado, desligado e crítico. |
| CAP-chat | AC-SR-11 | PASS | Abrir mostrou "Codex · Modelo padrão · Esforço padrão", contexto "Seleção · 4" e o aviso de dados, sem nenhuma chamada. Enviar fica desabilitado sem texto e sem IA. |
| CAP-chat | AC-SR-12 | PASS | `chat-lifecycle.qa.ts`: a reserva é anunciada antes do envio. Com o Codex no limite de uso, o Claude respondeu com os mesmos dados e a tela mostrou "O Codex atingiu o limite de uso." e "Claude Code · Modelo padrão · low". Com as duas indisponíveis: "O Codex atingiu o limite de uso e o Claude Code falhou.". Trocar nas Configurações voltou a Revisão e a pergunta seguinte usou a ferramenta salva. Sessão real (`live.qa.ts`): Codex e Claude Code autenticados responderam pelo executável em cerca de 11 s cada. |
| CAP-chat | AC-SR-13 | PASS | Durante a consulta, o texto "Consultando os dados…" aparece com campo e botão desabilitados. "Cancelar consulta" encerrou a CLI, e desligar a IA no meio descartou a resposta tardia sem acionar a reserva. "Limpar conversa" pede confirmação, cancelar mantém e confirmar limpa sem mexer nas marcas. A conversa sobreviveu à bandeja e foi descartada ao reiniciar, sem transcrição em `history.jsonl`, `audit.jsonl` ou `settings.json`. |
| CAP-chat | AC-SR-14 | PASS | O segundo turno levou `previous` com a primeira pergunta, e "sem internet" passou a dependência para Manter com o motivo offline. Saúde enviou `health: true`, pressão e nenhuma linha de arquivo, e a pergunta seguinte levou o turno anterior. Os turnos antigos foram marcados "Análise vencida" após a troca de contexto. |
| CAP-chat | AC-SR-15 | PASS | `a11y.qa.ts` em pt-BR escuro e inglês claro. A tecla Tab alcança "Perguntar ao Monitor" com foco visível e o foco vai ao campo. O guia oculta e reabre. Com movimento reduzido, a barra some e o texto permanece. Esc devolve o foco à comparação. Erros aparecem no idioma ativo. Em 980 e 1460 px não há transbordo, e as fontes Inter Variable e JetBrains Mono Variable carregaram. Resposta lenta não bloqueou leituras de 2 s nem a navegação. |
| CAP-consult | AC-SR-16 | PASS | `review-chat.qa.ts`: duas rodadas (Atividade e Reconstrução, depois Simulação) apareceram em "Ver consultas do Monitor", com ganho estimado e "package.json · Presente · npm". Vendor sem seleção enviou `selection: []` e mostrou "Mantenha vendor…". Demonstração real com Codex. |
| CAP-consult | AC-SR-17 | PASS | Caminho `C:\Windows`, ID `q999_1`, operação `delete` e `pressure` com IDs deram "Consulta recusada…" e uma única chamada cada, sem mudar a seleção. Texto `rd /s /q` foi exibido só como texto, sem modal nem lote. |
| CAP-consult | AC-SR-18 | PASS | Os prompts registrados não contêm caminho, marcador privado, `.env`, segredo, nome de usuário nem nome de arquivo. As linhas têm só `bytes`, `id` (qN_M), `reason`, `rule` e `signals`, e a reserva recebeu dados idênticos. Argumentos do Codex: `--sandbox read-only` com ferramentas desligadas. Argumentos do Claude: `--tools ""`, `--safe-mode`. A revisão automática anterior com caminhos fica separada. |
| CAP-consult | AC-SR-19 | PASS | Com 160 marcados foram enviadas 150 linhas (34.312 caracteres) e a tela mostrou "Análise parcial · 150 de 160 avaliados. Faltam 10." sem comparação, com as marcas intactas. A seleção reduzida foi coberta por inteiro. Uma terceira rodada foi recusada (rodadas 1, 2, 3). O prazo único de 30 s encerrou a reserva aos 30,4 s ("O Codex falhou e o Claude Code passou de 30 s sem responder."). |
| CAP-assess | AC-SR-20 | PASS | Na seleção mista com parecer `review` para tudo: dependência para "Revisar para exclusão manual", parcial para "Somente quarentena manual", e logs em uso e projeto ativo para "Manter" com o motivo local. O texto favorável foi substituído pela explicação local. |
| CAP-assess | AC-SR-21 | PASS | Manifesto, lockfile e npm exibidos. Sem rede, a dependência passa para Manter. `vendor` nunca é candidato. Real: o Claude Code manteve sem rede com o motivo local. |
| CAP-assess | AC-SR-22 | PASS | Logs: rotacionado para quarentena com "Há um registro mais novo…", log em uso para Manter. `coverage.qa.ts`: `target` com motivo `output` ("Saída de compilação identificada") e cache npm `shared` ("O cache pode servir a outros projetos"). Log único verificado por `consultation`. |
| CAP-selection | AC-SR-23 | PASS | Com filtro de categoria e com busca: 1 visível enviado e "Fora da consulta · 3". A comparação mostra Desmarcar, motivo, custo de recomposição, ganho e projeção sem alterar a lista, e orienta a marcar e perguntar de novo para incluir outro item. |
| CAP-selection | AC-SR-24 | PASS | Sair para Saúde e voltar, depois aplicar só uma retirada escolhida: só essa marca mudou e o histórico continuou vazio. Desfazer restaurou as marcas na rodada anterior. |
| CAP-selection | AC-SR-25 | PASS | Mudar marca expirou a resposta e "Preparar nova pergunta" preencheu o rascunho sem reenviar. Mudar a configuração de IA expirou os turnos. A resposta que chegou com o modal "Revisar e confirmar" aberto não mudou as linhas nem as marcas. Lista nova espera em "Nova lista pronta". |
| CAP-selection | AC-SR-26 | PASS | Executável: "1 apagar de vez (2,0 GB) · 3 quarentena (2,0 GB)". A régua projetou só +2,0 GB e não mudou ao desmarcar o item da quarentena. O caso 8,6 para 19,1 GB verificado por `selection-comparison.test.ts`. |
| CAP-batch | AC-SR-27 | PASS | RG-smoke do contrato e `recovery-review.spec.ts` na rodada anterior. Nesta rodada, "sim" no chat não abriu confirmação, e o lote manual em `comparison.qa.ts` foi iniciado só por `confirm-run`. |
| CAP-batch | AC-SR-28 | PASS | `recovery_batch` 0 falhas e lote real anterior. O alvo alterado e o projeto ativo foram pulados. |
| CAP-batch | AC-SR-29 | PASS | Diferença assinada no resumo e no Histórico, com a quarentena separada (rodada anterior). `recovery_batch` e `recovery-batch.test.ts` passaram. |
| CAP-batch | AC-SR-30 | PASS | Restauração com conflito e cancelamento na rodada anterior. `quarantine_flow` passou. |
| CAP-relief | AC-SR-31 | PASS | P1: só a antecipação em atenção, sem contagem de emergência e com zero chamadas de IA (assistente ligado). Depois do Desfazer, ao chegar ao crítico (65,4%) o episódio ficou `undone` e o EcoQoS desligado. Leitura inicial crítica segue a escada (3/3 no cenário da fase 2). Repetição após 60 s normais verificada por `pressure_recovery`. |
| CAP-consult | AC-SR-32 | PASS | A pergunta A (15 s) foi cancelada com a CLI encerrada, e B respondeu. Após 16 s, A não apareceu. As simulações não abriram modal nem histórico, e a preservação da proposta foi verificada por `consultation`. |
| CAP-selection | AC-SR-33 | PASS | Marcas trocadas e restauradas, e filtro trocado e restaurado durante a consulta, deram "Análise vencida…" sem reenvio. A revisão automática reclassificou `zeta` para manter e o desmarcou, e a comparação venceu. O lote consumiu o alvo e o "Desfazer" deixou de ser oferecido. A conferência ao aceitar depois de sair e voltar à tela passou. |
| CAP-batch | AC-SR-34 | PASS | `recovery_batch` e `quarantine_flow`: perda de espaço, erro de cópia, desconexão e interrupção preservaram a origem ou a cópia. Lote real da rodada anterior. |

## Commands executed and results

- `cargo test --manifest-path src-tauri/Cargo.toml --test pressure_recovery --test pressure_ladder --test pressure_classify --test residue_scan --test scan_rules_extended --test scan_rules --test consultation --test monitor_chat --test ai_review --test pressure_advisor --test recovery_batch --test quarantine_flow --test batch_execution --test pressure_autoclean --test settings_store`: PASS (exit code 0). 269 passaram, 0 falharam e 4 opcionais de IA e varredura real foram ignorados.
- `npm run test`: PASS (exit code 0), 341 de 341.
- `npm run check`: PASS (exit code 0), 0 erros e 0 avisos.
- `npx playwright test tests/e2e/pressure.spec.ts --grep "a killed app gives the priority back on reopen" --repeat-each=3`: PASS (exit code 0), 3 de 3, com carga incompressível temporária de 6 GiB liberada ao final.
- `npx playwright test tests/e2e/resource-recovery.spec.ts --grep "cooperative cache release"`: a primeira repetição falhou só na comparação aos 60 s, por ruído fora do alcance. A segunda passou (exit code 0).
- `node node_modules/@playwright/test/cli.js test --config=test-results/qa-recheck-20261214/playwright.config.ts`, com `review-chat`, `chat-lifecycle` (2), `comparison`, `discovery`, `coverage`, `a11y` (2), `pressure.qa` (P1 e P2), `protected` e `live`: PASS (exit code 0) em todos.
- `aioson rules:check . --changed`: PASS, RULES=OK, apenas avisos MED de tamanho de função em `app_state.rs:53` e `lib.rs:503`.
- `aioson prototype:check . --feature=safe-resource-recovery --strict`: PASS, 8 de 8.
- `aioson ac:test-audit . --feature=safe-resource-recovery --strict`: PASS. O aviso sobre `recovery_batch.rs` é limitação conhecida (OBS-15cc9f).
- `aioson feature:trace . --feature=safe-resource-recovery --json`: `gaps: []`, visual medido e atual.

## Production-path smoke

- Entry: `src-tauri/target/release/aioson-os-monitor.exe`, janela principal no WebView2, com dados, quarentena (D:) e perfil descartáveis.
- Trigger: no Painel, "Analisar agora". Na Revisão, marcar quatro itens, abrir "Perguntar ao Monitor", perguntar duas vezes, abrir "Ver consultas do Monitor", comparar, aplicar uma retirada e confirmar um lote manual. Em Saúde, subida de memória até atenção e depois crítico, com "Desfazer" no degrau 1.
- Real boundary: comandos Tauri `ask_monitor`, `check_comparison`, `cancel_monitor`, `get_scan_snapshot`, `get_pressure_snapshot` e `get_history`. Também a CLI do provedor via stdin e o controle de processos do Windows (prioridade e EcoQoS lidos por `GetProcessInformation`).
- State change: só a marca escolhida mudou. O lote removeu apenas o `node_modules` confirmado. O trabalho elegível ficou com `BelowNormal` e EcoQoS na antecipação, e sem EcoQoS após o Desfazer. O cache Pillow foi de 103 para 0 blocos no braço cooperativo.
- Visible result: na Revisão, achados com motivo local, "Análise parcial · 150 de 160", régua +2,0 GB e quarentena separada. Em Saúde, "Freio antecipado em cargo fake-build", "Você desfez o freio neste episódio." e leituras antes, depois e após 60 s.

## Prototype fidelity and approved deviations

O protótipo aprovado pertence à feature, e `prototype:check --strict` confirmou as 8 interações vinculadas. A medição visual em `visual-evidence.json` está atual (`stale: false`). Os desvios aprovados no PRD foram observados:

- dados reais no lugar de exemplos;
- sem controles de simulação;
- comparação por diferença individual;
- régua só com a remoção direta e quarentena indicada fora do C:;
- nenhuma pergunta enviada ao abrir a tela.

## Prototype binding resolution

Vínculo atual: `.aioson/briefings/safe-resource-recovery/prototype.html` e `prototype-manifest.md`, dono `safe-resource-recovery`, identidade `project` em `.aioson/context/identity.md`. Nenhuma referência histórica excluída.

## Engineering-control evidence and recovery

- **Pressão:** freios reversíveis restaurados após morte forçada (3/3). A antecipação respeitou a faixa de atenção e o Desfazer. A emergência cancelou a consulta.
- **Privacidade e autoridade:** prompts sem caminhos nem marcadores nos dois provedores, e operações inválidas recusadas.
- **Concorrência:** respostas fora de ordem e contexto vencido descartados sem reenvio.
- **Perda de dados:** lote só por confirmação, com o alvo consumido não restaurável pelo Desfazer.
- **Acessibilidade:** foco, idiomas, temas, larguras e movimento reduzido.

As cargas temporárias de memória foram liberadas, e a memória total ficou abaixo de 66%, longe dos 80% da instância instalada.

## Regression/security notes

- A CLI substituta só existe no PATH da instância de teste. A sessão real usou `CODEX_HOME` e `CLAUDE_CONFIG_DIR` reais, apenas para leitura das credenciais.
- O `scanProfile` dos e2e redireciona `CLAUDE_CONFIG_DIR` para o sandbox, e isso explica o `loggedIn false` da rodada anterior.
- OBS-774a5f registra o risco de `each_key_duplicate` com local não lido repetido. Corrigir a deduplicação no backend ou a chave na Revisão é uma tarefa futura, fora desta entrega.
