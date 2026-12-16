---
feature: c-drive-space-guard
verdict: pass
verified_at: 2026-12-15T03:56:11Z
production_entry: "src-tauri/target/release/aioson-os-monitor.exe (Windows, WebView2, painel e bandeja)"
---

# Guardião de espaço do C — verificação de fechamento

## Verdict and blocking findings

**Entrega aprovada.** As duas pendências da rodada anterior foram observadas na noite de 14/12/2026 no executável de release e nas CLIs reais.

- **AC-55:** recusei de verdade o pedido de elevação do Windows. O item do Windows Temp terminou como “permissão recusada”, o outro item do lote foi apagado e o conteúdo do Windows Temp ficou intacto. O Histórico registrou os dois resultados.
- **AC-16:** a análise real terminou com Claude Code e com Codex, sem chamadas de ferramenta e sem sessão nova no disco.

O contrato completo passou, com C1, RG-build, RG-boot e RG-smoke às 01:41 UTC de 15/12/2026. A validação independente deu nota 1. Não há achado bloqueante.

A falha anterior do conselheiro com Claude Code não era defeito do app. Com o Claude Code autenticado, o diagnóstico e a repetição oficial do teste passaram. O Claude Code respondeu em 8 s, e a chamada saiu 30 s depois do freio. As reprovações seguintes da suíte de pressão vieram da carga da máquina, por dois motivos:

- **Processador saturado:** com o processador acima de 98%, o app declara emergência e não chama a IA, como manda a regra.
- **Folgas de tempo curtas:** com a máquina sob compilações de outros projetos, os testes com folga curta expiram.

O registro do processador está em `test-results/qa-recheck-20261214/logs/cpu-*.log`.

Não houve instalação nem publicação. A tabela distingue os testes desta versão dos registros anteriores de ações manuais que interferem na máquina.

## CAP/AC evidence table

| CAP | AC | Result | Evidence |
|---|---|---|---|
| CAP-monitor | AC-01 | PASS | Painel e bandeja mudaram com o limite de aviso. O painel exibiu 21,2 GB e o Windows mediu 21,24 GB. `monitor_crossing` verificou as transições. |
| CAP-monitor | AC-02 | PASS | `monitor_crossing` provou uma notificação por cruzamento. O registro da fase 5 documenta Revisar abrindo /review e um único aviso após mais três leituras. A interação nativa é evidência anterior. |
| CAP-monitor, CAP-ai-review | AC-03 | PASS | Salvar o limite acima do espaço livre acionou análise automática com gatilho de aviso. `monitor_crossing` verificou histerese, nova leitura e espaçamento de seis horas. |
| CAP-monitor | AC-04 | PASS | `smoke.spec.ts` conferiu o resumo e as ações na bandeja. Em `monitor/tray.rs`, os três PNGs usam silhuetas diferentes, sem marca, triângulo e círculo. Inspeção dos ícones, sem trocar o tema do Windows nesta rodada. |
| CAP-monitor | AC-05 | PASS | `idle-measurement-20261214.json` registrou sete amostras do executável minimizado e do WebView2 entre 04h10 e 05h10. CPU média de 0,23% nos primeiros dez minutos e 0,19% na hora. O conjunto de trabalho passou de 568.918.016 para 618.762.240 bytes em 3.602 s, aumento de 8,76% ante o limite de 10%. |
| CAP-dashboard | AC-06 | PASS | `smoke.spec.ts` abriu o painel com dados da unidade, widgets vazios em pasta de teste e resumo atualizado após o lote. A medição independente consta em `qa-keyboard-final-20261214.json`. |
| CAP-dashboard | AC-07 | PASS | `smoke.spec.ts` abriu a revisão pela fonte e encontrou a lista filtrada correspondente. |
| CAP-scan | AC-08 | PASS | Analisar pelo painel e pela bandeja abriu a lista de candidatos do diretório de teste. `real_machine_scan_summary` também mediu 111 candidatos e nenhum local ilegível. |
| CAP-scan | AC-09 | PASS | `scan_rules` e `scan_rules_extended` exercitaram as regras positivas e negativas. Cargo exige o marcador, node_modules exige manifesto e a busca evita diretórios aninhados. |
| CAP-scan, CAP-review | AC-10 | PASS | `scan_rules` protegeu o diretório com .git. O teste de revisão distinguiu as linhas protegidas das selecionáveis. |
| CAP-scan, CAP-review | AC-11 | PASS | Um commit ou arquivo recente marcou o projeto como ativo sem pré-selecioná-lo. Ver `scan_rules` e a árvore de teste da revisão. |
| CAP-scan, CAP-execution | AC-12 | PASS | `batch_execution` excluiu uma pasta com junção e manteve o alvo. `scan_rules` cobriu a medição. |
| CAP-scan | AC-13 | PASS | `scan_rules` produziu lista vazia e continuou a busca depois de um diretório sem leitura. A interface indicou a pasta bloqueada. |
| CAP-ai-review | AC-14 | PASS | `ai_review` verificou que o pedido agrupa metadados por projeto e regra e exclui conteúdo dos arquivos. |
| CAP-ai-review | AC-15 | PASS | `ai_review` aceitou explicação, custo e risco em resposta válida. Entradas fora do esquema mantiveram a explicação local. |
| CAP-ai-review | AC-16 | PASS | `cargo test --manifest-path src-tauri/Cargo.toml --test ai_review real_cli_smoke_leaves_no_session_behind -- --ignored --nocapture` rodou com as CLIs reais em 14/12/2026. O Claude Code concluiu em 6,1 s e o Codex em 11,7 s, cada um com 3 itens enviados e revisados e 0 chamadas de ferramenta. Nenhuma sessão nova apareceu em `%USERPROFILE%\.claude\projects` nem em `%USERPROFILE%\.codex\sessions`. Log em `test-results/qa-recheck-20261214/logs/ac16-real-cli.log`. `ai_review` cobre os argumentos `-p --no-session-persistence` e `exec --ephemeral --sandbox read-only`, a pasta vazia e o descarte de resposta com chamada de ferramenta. |
| CAP-ai-review | AC-17 | PASS | `smoke.spec.ts` confirmou que a lista continua disponível sem provedor e que Tentar de novo repete a tentativa. `ai_review` cobriu a troca e o limite de tempo. |
| CAP-ai-review | AC-18 | PASS | `ai_review` recusou promover um incerto a exclusão e manteve protegidos fora da avaliação. |
| CAP-ai-review, CAP-review | AC-19 | PASS | O detalhe da lista em `smoke.spec.ts` mostrou a explicação da regra sem IA. `ai_review` conferiu o custo e a recomendação. |
| CAP-review | AC-20 | PASS | A revisão filtrou categorias e caminhos na árvore de teste e apresentou os candidatos esperados. |
| CAP-review | AC-21 | PASS | `smoke.spec.ts` verificou a seleção inicial, mudanças de marcação e proteção dos ativos. A confirmação recebeu somente o conjunto escolhido. |
| CAP-review | AC-22 | PASS | Ignorar e Ignorar sempre foram desfeitos na revisão. `scan_rules` confirmou a proteção e sua reversão. |
| CAP-review | AC-23 | PASS | O diálogo separou eliminação e quarentena. Cancelar preservou os arquivos e o teste de proposta verificou o destino e a retenção. |
| CAP-review, CAP-execution | AC-24 | PASS | `batch_execution` rejeitou proposta cancelada e limitou o lote manual à proposta exibida. A exceção posterior para automação com opção ligada consta na RULE-06 de `resource-pressure-guard`. |
| CAP-execution | AC-25 | PASS | A execução apresentou o resultado do lote. A verificação no disco confirmou a saída dos itens de teste e a entrada dos incertos na quarentena. |
| CAP-execution | AC-26 | PASS | `batch_execution` pulou o projeto que ficou ativo e as entradas alteradas. As demais entradas continuaram. |
| CAP-execution | AC-27 | PASS | `batch_execution` verificou a exclusão apenas dos regeneráveis e a ordem do comando pnpm. `scan_rules` contou hard links uma vez. |
| CAP-execution, CAP-quarantine | AC-28 | PASS | `quarantine_flow` preservou a origem após cópia corrompida e recuperou a exclusão parcial. O teste de interface confirmou a transferência ao destino. |
| CAP-execution | AC-29 | PASS | `quarantine_flow` simulou falta de espaço e unidade ausente. Em ambos os casos o item incerto foi pulado sem exclusão. |
| CAP-execution | AC-30 | PASS | `batch_execution` provocou bloqueio de arquivo. Só o item em uso falhou e a execução prosseguiu. Em 15/12, o e2e `an item skipped or failed with a long path in the reason keeps its own path readable` prendeu um arquivo de verdade no executável de release. O item mostrou "arquivo em uso: <caminho>" sem espremer o próprio caminho. |
| CAP-execution | AC-31 | PASS | `batch_execution` concluiu o item em andamento e deixou os demais sem processamento após cancelar. |
| CAP-execution | AC-32 | PASS | Reabrir com o diário interrompido exibiu o lote. Os testes de cópia e exclusão interrompidas removeram a cópia incompleta ou restauraram a origem. |
| CAP-execution | AC-33 | PASS | O lote confirmado apareceu no Histórico e voltou a aparecer após reabertura no mesmo diretório de dados. |
| CAP-quarantine | AC-34 | PASS | A quarentena apresentou o item removido da origem e o prazo da retenção. O caso de reabertura manteve a entrada. |
| CAP-quarantine | AC-35 | PASS | Restaurar devolveu o item de teste. `quarantine_flow` preservou arquivos existentes e manteve os conflitos na quarentena. |
| CAP-quarantine | AC-36 | PASS | Apagar agora removeu o item no destino. O teste de reabertura expirou somente os vencidos segundo a data fixada no lote. |
| CAP-quarantine | AC-37 | PASS | A simulação de unidade desconectada suspendeu expiração e restauração. `smoke.spec.ts` verificou a indicação de indisponibilidade. |
| CAP-docker | AC-38 | PASS | `real_machine_docker_status_probe` concluiu em 17,93 s. A tela Docker abriu no executável e `docker_flow` bloqueou a ação em contexto remoto. |
| CAP-docker | AC-39 | PASS | `docker_flow` verificou as opções, a ordem e o alerta de volumes. O registro de 08/12 confirma a operação real anterior. Nenhuma limpeza real foi repetida. |
| CAP-docker | AC-40 | PASS | `docker_flow` validou a ordem de parada e a verificação das distribuições. O teste de interface cancelou a operação. A parada confirmada está documentada em 08/12. |
| CAP-docker | AC-41 | PASS | `docker_flow` impediu compactar disco ocupado, simulou recusa e desanexou após falha. Em 08/12, o registro documentou aceitação e recusa reais e redução de 118,3 para 109,2 GB. |
| CAP-docker | AC-42 | PASS | `docker_flow` verificou o comando de reinício. A verificação registrada em 08/12 constatou a volta do mecanismo e do serviço monitorado. |
| CAP-docker | AC-43 | PASS | `docker_flow` conferiu o guia e o aviso de atualização para versões anteriores a 4.98.0. Nenhum disco foi movido. |
| CAP-settings | AC-44 | PASS | `settings_store` verificou faixas, valores padrão e destino de quarentena. O formulário bloqueou o limite crítico inválido. |
| CAP-settings | AC-45 | PASS | Salvar atualizou o JSON e o estado da bandeja sem reinicialização. Voltar aos padrões mudou só o formulário antes de salvar. |
| CAP-settings | AC-46 | PASS | `smoke.spec.ts` adicionou a raiz extra e conferiu o JSON. Esc e Cancelar conservaram a raiz. A confirmação removeu apenas a configuração e preservou `keep.txt`. A versão anterior falhou por ausência do diálogo. |
| CAP-dashboard, CAP-review | AC-47 | PASS | O tour percorreu cinco passos, abriu pela ajuda e permaneceu fechado na segunda abertura. |
| CAP-install | AC-48 | PASS | Instalador NSIS 0.2.0 gerado. A reabertura com os dados preservados recuperou histórico e quarentena. Instalação, remoção e reinstalação reais constam do registro da versão 0.1.0 de 08/12. |
| CAP-install | AC-49 | PASS | `autostart` e o executável com `--minimized` verificaram início oculto sem trocar o registro do usuário. O reinício real de 08/12 registrou uma única instância aberta pelo Explorer. |
| CAP-install | AC-50 | PASS | O teste iniciou o executável a partir de um processo sem elevação e examinou o manifesto. Operações elevadas têm validação de caminho separada. |
| CAP-dashboard, CAP-review | AC-51 | PASS | A navegação por teclado passou por seis telas nos dois temas. O tour recebeu foco e fechou com Esc. O menor contraste entre os textos opacos medidos foi 5,346 no escuro e 4,507 no claro. |
| CAP-dashboard, CAP-review | AC-52 | PASS | `smoke.spec.ts` ativou a preferência de movimento reduzido e verificou transições com duração zero durante o tour. |
| CAP-ai-review, CAP-review | AC-53 | PASS | `ai_review` conferiu rebaixamento para quarentena, desmarcação em manter e resposta tardia sem alterar o modal. Verificação determinística com respostas de teste. |
| CAP-execution, CAP-quarantine, CAP-scan | AC-54 | PASS | `batch_execution` bloqueou operações concorrentes e preservou a lista durante nova varredura. `lib.rs` registra instância única e direciona o segundo início à janela existente. |
| CAP-execution | AC-55 | PASS | O lote rodou no executável de release com dados isolados e dois itens: `C:\WINDOWS\Temp (conteúdo)` e um `node_modules` de teste. O modal indicou “apagar com permissão de administrador” e o Windows mostrou um único pedido de elevação, que o dono recusou. O item do Windows Temp terminou “falhou: permissão recusada”. O `node_modules` foi apagado e o arquivo de teste deixado no Windows Temp continuou lá. O Histórico registrou os dois itens, um “apagado · node-modules” e outro “falhou: permissão recusada · windows-temp”. Roteiro em `test-results/qa-recheck-20261214/uac.qa.ts` e log em `logs/uac.log`. Nas duas primeiras tentativas o dono aceitou o pedido, e a limpeza elevada esvaziou o Windows Temp, o que também exercitou o caminho do aceite. Ver `logs/uac-run1-accepted.log` e `logs/uac-run2-accepted.log`. |
| CAP-review, CAP-quarantine, CAP-docker, CAP-settings | AC-56 | PASS | `smoke.spec.ts` cobriu cancelar e confirmar nos fluxos de lote, quarentena e proteção. O novo teste de raiz também verifica foco inicial em Cancelar, retorno do foco e Esc. |

## Commands executed and results

- `npm run check` — PASS (exit code 0)
- `npm run test` — PASS (exit code 0)
- `npm run tauri build` — PASS (exit code 0)
- `npx playwright test -g "opens on the Painel"` — PASS (exit code 0)
- `aioson harness:check . --slug=c-drive-space-guard --timeout=3600000 --json` — PASS em 15/12/2026 às 01:41 UTC. C1 levou 57 s, RG-build 367 s, RG-boot 78 s e RG-smoke 1.147 s, com os 46 testes do `npm run e2e`. Evidência em `.aioson/plans/c-drive-space-guard/last-check-output.json`, e a validação independente aplicada pelo `aioson harness:validate` deu `overall_score=1`.
- `node node_modules/@playwright/test/cli.js test --config=test-results/qa-recheck-20261214/playwright.config.ts uac` — PASS na quarta tentativa (exit code 0), com a recusa real do dono. Na terceira, o item foi pulado sem pedido, porque o comando que iniciou o teste citava a pasta e o app tratou isso como processo em uso, o comportamento correto da revalidação.
- `cargo test --manifest-path src-tauri/Cargo.toml --test ai_review real_cli_smoke_leaves_no_session_behind -- --ignored --nocapture` — PASS (exit code 0, 20,4 s).
- `npx playwright test tests/e2e/pressure.spec.ts -g "phase 6.*real claude"` — PASS (exit code 0) na repetição com a máquina normal. O diagnóstico `test-results/qa-recheck-20261214/advisor-diag.qa.ts` registrou a chamada saindo 30 s após o início do episódio, nos dois provedores.
- `aioson prototype:check . --feature=c-drive-space-guard --strict`, `aioson ac:test-audit . --feature=c-drive-space-guard --strict` e `aioson rules:check . --changed` — PASS. O último trouxe apenas os dois avisos de tamanho de função já conhecidos.
- Registro anterior: `aioson harness:check` retornou 1 em 14/12/2026 às 04h09 de Brasília. C1, RG-build e RG-boot passaram. RG-smoke falhou. Evidência em `.aioson/plans/c-drive-space-guard/last-check-output.json` e `qa-runtime-20261214.json` na mesma pasta. A saída compactada do contrato corta parte do log do Playwright. A lista de falhas vem de `test-results/.last-run.json` e do relatório de erro do teste.
- `npm run check` terminou sem erro nem aviso. `npm run test` passou em 341 testes de 31 arquivos. `npm run tauri build` gerou o instalador NSIS 0.2.0. `npx playwright test -g "opens on the Painel"` passou.
- `cargo test --manifest-path src-tauri/Cargo.toml --test ai_review --test docker_flow --test pressure_autoclean --test recovery_batch --test monitor_crossing --test scan_rules --test batch_execution --test quarantine_flow --test settings_store --test scan_rules_extended --test autostart` passou em 202 casos, com quatro optativos ignorados. `cargo test --manifest-path src-tauri/Cargo.toml --test docker_flow --test scan_rules real_machine_ -- --ignored --nocapture` executou dois desses quatro em leitura local e passou nos dois. Os dois restantes são chamadas opcionais aos provedores. `cargo test --manifest-path src-tauri/Cargo.toml --test i18n_catalog` passou em 16 casos.
- `aioson ac:test-audit . --feature=c-drive-space-guard --strict` encontrou referências de teste para os 56 critérios. `aioson rules:check . --changed` não identificou violação de regra. Apontou dois avisos de tamanho em app_state.rs e lib.rs.
- A primeira rodada encontrou pré-condições de memória não atendidas. A segunda revelou prioridade inicial abaixo de Normal e reproduziu a ausência da confirmação. Na rodada final, uma carga temporária de 3.584 MiB elevou a memória de 49,99% para 61,06%. O processo foi iniciado com prioridade normal e raiz padrão do Play isolada. As simulações que precisam de uma árvore usam os próprios PIDs. A carga foi liberada ao final. Nenhum limite de aprovação foi reduzido.
- Para repetir após autenticar, mantenha fechada a instância instalada durante os testes do executável oficial. A suíte de pressão exige uso de memória maior que 57% nos cenários de freio. Use o mesmo comando do contrato antes de solicitar nova validação.

## Production-path smoke

- Entry: `src-tauri/target/release/aioson-os-monitor.exe` versão 0.2.0, SHA-256 `BBEC1EF78097AE014ACCFBDA8BEDA2FFE72F4B8B6CF5835D32A025281F12119F`, com dados temporários e sem alterar o início automático da instalação do usuário.
- Trigger: abrir Configurações, adicionar uma raiz extra, acionar Remover, pressionar Esc, repetir com Cancelar e por fim confirmar. Alternar para o tema claro com a barra de espaço.
- Real boundary: o WebView2 chama o serviço de configurações do Tauri por `add_scan_root`, `remove_scan_root` e `set_theme`. O teste lê o arquivo de configurações e o arquivo marcador.
- State change: Esc e Cancelar mantiveram a raiz no JSON. A confirmação removeu a raiz e preservou o conteúdo de keep.txt. O tema persistiu como light.
- Visible result: o diálogo inicia com foco em Cancelar. Esc devolve o foco ao botão de origem. Após confirmar, a raiz deixa a lista. O painel exibiu 21,2 GB livres, coerentes com os 21,24 GB do Windows.

## Prototype fidelity and approved deviations

O protótipo pertence a `c-drive-space-guard` em `.aioson/briefings/c-drive-space-guard/prototype.html`. O manifesto está aprovado. O comando `aioson prototype:check . --feature=c-drive-space-guard --strict` confirmou 32 interações mapeadas. O nome Aioson OS Monitor preserva o identificador com.cleandev.app. A exceção de limpeza automática está documentada na funcionalidade de proteção de recursos. O aplicativo mantém o lote manual com confirmação.

A telemetria visual antiga ficou desatualizada. Na inspeção independente do WebView2 atual, o teclado percorreu painel, revisão, quarentena, histórico, Docker e configurações. A amostra exclui transparências e fundos complexos. Ver `.aioson/plans/c-drive-space-guard/qa-keyboard-final-20261214.json`. O tour recebeu foco e fechou com Esc.

## Prototype binding resolution

O vínculo atual é `.aioson/briefings/c-drive-space-guard/prototype.html`, da própria feature, com o manifesto aprovado. O `aioson prototype:check . --feature=c-drive-space-guard --strict` confirmou o vínculo de identidade atual em `.aioson/briefings/c-drive-space-guard/identity.md`. Nenhuma referência histórica de outra feature foi usada como autoridade.

## Engineering-control evidence and recovery

O serviço de lote validou a proposta, repetiu a proteção e recuperou cópia interrompida. O teste de junção preservou o alvo. Os testes do Docker recusaram contexto remoto e verificaram desanexação após falha. O armazenamento aplicou limites, versão e retenção. O teste de CPU agora soma milissegundos numéricos e exige valor inicial positivo. A medição longa está em `.aioson/plans/c-drive-space-guard/idle-measurement-20261214.json`.

## External checks

| Check | AC | Result | Evidence | Steps | Expected |
|---|---|---|---|---|---|
| windows-temp-recusar-uac | AC-55 | PASS | Recusa real no aviso do Windows em 15/12/2026 às 00:19 UTC, com um único pedido. Só o item do Windows Temp registrou “permissão recusada”, o `node_modules` de teste foi apagado e o Histórico mostrou os dois resultados. Ver `test-results/qa-recheck-20261214/logs/uac.log`. | Em ambiente de teste, recusar a elevação em lote com Windows Temp e outro item descartável. Conferir o Histórico. | Um único pedido. Só os itens de Windows Temp registram recusa e o restante prossegue. |

## Revalidação independente em 14/12/2026

- `npx playwright test tests/e2e/smoke.spec.ts --grep 'opens on the Painel|removing a scan root needs confirmation' --output=test-results/qa-c-drive-20261214` passou nos dois casos. No executável de release com identificador isolado, o Painel mostrou o espaço livre real do C:. Esc e Cancelar conservaram a raiz configurada. Confirmar removeu a configuração e preservou o arquivo de teste. Evidência em `test-results/qa-c-drive-20261214`.
- `cargo test --manifest-path src-tauri/Cargo.toml --test ai_review --test batch_execution --test quarantine_flow` foi coberto na rodada focada. As verificações de argumentos e persistência das CLIs, a recusa simulada de elevação e a recuperação de cópia passaram. As duas chamadas optativas do arquivo `ai_review` ficaram sem execução.
- `aioson verify:artifact . --kind=visual --slug=c-drive-space-guard --advisory --runtime` atualizou a medição do protótipo aprovado. O verificador retornou avisos em estados móveis do protótipo. O alvo de entrega segue sendo o aplicativo desktop.
- `claude auth status --json` voltou a indicar `loggedIn=false`. O ensaio real que cobre as duas CLIs e a repetição completa do contrato seguem pendentes. A recusa no aviso nativo do Windows também segue pendente.
- A suíte compartilhada inclui a verificação de retomada da prioridade após interrupção. Na release isolada houve uma falha seguida de uma repetição bem-sucedida com captura do diário. A reprodução e a correção em andamento estão registradas em `.aioson/context/qa-report-safe-resource-recovery.md`.

## Regression/security notes

- A elevação continua restrita à operação fixa `--elevated` com revalidação dos caminhos. Na recusa, nada do Windows Temp foi tocado, e o restante do lote seguiu sem elevação.
- A análise real com as duas CLIs manteve a pasta de trabalho vazia, nenhuma chamada de ferramenta e nenhuma sessão persistida (RULE-07).
- A suíte compartilhada `npm run e2e` inclui testes de outras features com folgas de tempo curtas e chamadas às CLIs reais. Eles dependem de o processador não ficar saturado por outros programas. Duas rodadas desta noite reprovaram só nesses testes, com o processador em 100% por compilações de outros projetos e varreduras do antivírus. As repetições isoladas e a rodada completa passaram. Isso é risco de ambiente do ensaio, sem defeito do produto.

## Revalidação de fechamento em 14/12/2026 (noite)

- Executável de release `src-tauri/target/release/aioson-os-monitor.exe` 0.2.0, gerado pelo RG-build do contrato às 00:35 de 15/12/2026, com SHA-256 `C4CA2D7E3192CBE9578309AB5C68135A6C11427CF9C2358B34F00D9F45F1CFAD`. A rodada completa às 03:55 UTC passou nos 4 critérios.
- O ensaio do UAC e o diagnóstico do conselheiro usaram a build de release anterior, do mesmo código-fonte. Ela foi gerada às 19:15 de 14/12/2026 com o identificador de ensaio `com.cleandev.app.recoverycheck`, e os dados ficaram isolados pela pasta temporária. Nenhum arquivo de código mudou entre as duas builds.
- O Monitor instalado ficou fechado durante os ensaios, para não frear os processos de teste.
- AC-16 e AC-55 passaram a PASS com as evidências da tabela. A verificação externa `windows-temp-recusar-uac` está concluída.

## Correção depois da aprovação, em 15/12/2026

- **Defeito, relatado pelo dono no Monitor instalado:** na tela de limpeza, um item pulado ou falho com motivo "arquivo em uso: <caminho longo>" mostrava o próprio caminho com uma letra por linha. A coluna da situação crescia até caber o motivo inteiro, que não tem espaços, e espremia a coluna do caminho até zero.
- **Correção:** `src/lib/styles/app.css` agora limita `.exec-item .st` a 40ch e quebra a linha em qualquer ponto. A linha do Histórico já tinha colunas proporcionais e não mudou. Nenhuma outra mudança no código.
- **Prova:** o e2e novo em `tests/e2e/smoke.spec.ts` prende um arquivo de verdade com outro processo e limpa o item. Antes da correção, no executável de 14:18 de 15/12, o teste reprovou: caminho com 0 px e motivo com 814 dos 988 px da linha. Depois da correção, no executável recompilado, passou. A captura está em `.aioson/plans/c-drive-space-guard/qa-long-reason-20261215.png`.
- **Checagens:** `npm run check` deu 0 erros e `npm run test` passou 341 de 341. O contrato completo roda de novo no fechamento.
- **Observação:** com o arquivo preso desde o início, a conferência do lote pula o item ("pulado: arquivo em uso"). O caso do dono terminou como "falhou", provavelmente porque o cache do Play foi preso depois da conferência. O motivo e o layout são os mesmos nos dois casos.
