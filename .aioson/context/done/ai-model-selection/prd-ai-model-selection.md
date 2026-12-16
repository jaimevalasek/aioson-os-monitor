---
feature: ai-model-selection
classification: MEDIUM
feature_completeness: required
product_scope: approved
prd_ready: approved
sheldon_review: approved
prototype: .aioson/briefings/ai-model-selection/prototype.html
prototype_status: current
prototype_feature: ai-model-selection
identity: .aioson/context/identity.md
identity_status: project
---

# Modelo e esforço de raciocínio no Aioson OS Monitor

## Vision

Ao revisar o disco ou receber orientação durante um episódio de pressão, o dono quer saber qual modelo vai analisar os dados, quanto esforço pediu e quem pode assumir se a primeira tentativa falhar. Em **Configurações → Revisão por IA**, ele define uma escolha para Claude Code e outra para Codex, confere a sequência e salva. A próxima análise respeita essas escolhas, inclusive quando o Monitor está na bandeja.

## Problem and users

O usuário é o dono de uma máquina de desenvolvimento com Windows. Hoje pode escolher a CLI, a reserva e o prazo. A revisão do disco e a IA conselheira usam os mesmos ajustes. O Monitor pede esforço baixo ao Claude Code e deixa o Codex determinar modelo e esforço. Trocar a configuração pessoal do Codex não resolve o problema, pois a chamada do Monitor ignora essa configuração.

Uma reserva ligada de fábrica pode acionar um modelo que o dono nunca escolheu. Ao selecionar um principal específico, ele quer controlar também esse consumo. **Se o principal escolhido falhar e a reserva estiver no padrão, a análise termina só com as regras locais.** Quem mantém o principal no padrão conserva a política anterior.

## Feature Capability Map

| CAP | Promised outcome | Actor / trigger | Scope decision | Rationale |
|---|---|---|---|---|
| CAP-MS-catalog | Conhecer e atualizar os modelos de texto e níveis disponíveis em cada CLI. | Dono abre a seção ou atualiza os modelos. | required | Conta e versão podem mudar a oferta sem atualização do Monitor. |
| CAP-MS-choice | Escolher e recuperar o modelo e o esforço de cada provedor, mesmo após inverter a ordem ou reiniciar. | Dono edita, salva e reabre Configurações. | required | O nível depende do modelo e a escolha acompanha o provedor. |
| CAP-MS-reserve | Prever a ordem e limitar a reserva a uma segunda tentativa autorizada dentro do prazo. | Dono configura a reserva ou o principal falha. | required | A decisão F1, `explicit-backup`, evita consumo com uma reserva implícita depois de uma escolha explícita. |
| CAP-MS-use | Aplicar a escolha salva ao revisar candidatos à limpeza e ao consultar a conselheira, com resultado identificável. | Monitor inicia uma revisão ou uma consulta elegível. | required | A escolha precisa chegar à chamada que produz a orientação. |

## Source Coverage

| Promise | Product decision | CAP / AC | Evidence / rationale |
|---|---|---|---|
| PROM-001 | required | CAP-MS-choice / AC-MS-04, AC-MS-07, AC-MS-08 · CAP-MS-reserve / AC-MS-10, AC-MS-11, AC-MS-12, AC-MS-13 | Pedido de escolha por provedor. Decisão F1 aceita na rodada 1, opção `explicit-backup`, em `.aioson/briefings/ai-model-selection/refinement-feedback.applied-round1.json`. A decisão se apoia em `.aioson/briefings/ai-model-selection/briefings.md`, `src-tauri/src/settings/store.rs`, `src-tauri/src/ai/mod.rs` e `src-tauri/src/pressure/service.rs`. |
| PROM-002 | required | CAP-MS-choice / AC-MS-05, AC-MS-06 · CAP-MS-use / AC-MS-14, AC-MS-15, AC-MS-16 | O esforço compatível acompanha o modelo de cada tentativa na revisão e na conselheira. |
| PROM-003 | required | CAP-MS-catalog / AC-MS-01, AC-MS-02, AC-MS-03 | O pedido de atualização da lista e controle do consumo corresponde ao registro OBS-feb35e e à consulta do catálogo descrita no briefing. |

A conferência de `.aioson/briefings/ai-model-selection/refinement-report.md` e do arquivo aplicado confirmou a seleção única e o conteúdo aprovado em 12/12/2026. A alternativa `default-backup` não foi escolhida. Sugestões sem aceite, pendentes ou de outras rodadas não entram no escopo.

## Current System Fit

| CAP | Existing behavior / evidence | Fit decision | Required product delta |
|---|---|---|---|
| CAP-MS-catalog | `src-tauri/src/ai/provider.rs` encontra as duas CLIs e prepara análises. Em `src-tauri/src/lib.rs`, a consulta de chamadas devolve os comandos de exemplo. Nenhuma dessas ações lista os modelos disponíveis. | new | Consultar capacidades por provedor sem análise, com atualização e recuperação independentes. |
| CAP-MS-choice | `src/routes/settings/+page.svelte`, `src/lib/settings-validation.ts`, `src-tauri/src/settings/validate.rs` e `src-tauri/src/settings/store.rs` já distinguem edição, padrões e gravação de provedor, reserva e prazo. `src/routes/settings/settings-page.test.ts` e `src-tauri/tests/settings_store.rs` cobrem esse fluxo. | extend | Guardar as duas preferências com o formulário atual, preservar arquivos antigos e mostrar a compatibilidade antes de salvar. |
| CAP-MS-reserve | `src-tauri/src/ai/mod.rs` ordena as tentativas pelo provedor e pela chave de reserva. `src-tauri/src/pressure/settings_service.rs` exibe a ordem na tela de pressão. `src-tauri/tests/ai_review.rs` cobre o prazo compartilhado. | extend | Aplicar F1 (`explicit-backup`) à sequência mostrada e executada nos dois usos. Exibir os parâmetros do rascunho em vez de uma sequência fixa. |
| CAP-MS-use | `src-tauri/src/ai/service.rs` e `src-tauri/src/pressure/service.rs` leem os mesmos ajustes. `src/lib/review.ts` e `src/lib/pressure-advisor.ts` mostram o resultado sem explicar de forma consistente a troca que teve sucesso. `src-tauri/src/pressure/advisor.rs` coordena a consulta por episódio. `src-tauri/src/ai/provider.rs` fixa esforço baixo só para Claude Code. `src-tauri/tests/pressure_advisor.rs` cobre cancelamento e reserva. | extend | Cada tentativa usa a preferência do próprio provedor. Explicar também por que a reserva assumiu, mantendo os limites de atuação e o cancelamento existentes. |

## MVP scope

A entrega cobre os dois provedores instalados, Sem IA, catálogo atualizável, preferências locais por provedor, prévia das tentativas e execução nas duas análises. O prazo continua sendo um só. A tela de pressão continua dona da chave da conselheira.

**Por que consultar as CLIs.** Uma lista fixa exigiria revisar o Monitor a cada mudança de oferta. Digitar identificadores livres repassaria ao dono a verificação de compatibilidade. A consulta local permite escolher entre as opções anunciadas e exige mostrar falhas sem apagar o que foi salvo. A [verificação local de 12/12/2026](../../researchs/ai-model-selection/summary.md) encontrou níveis diferentes por modelo e uma entrada sem níveis. O contrato usa as capacidades disponíveis na instalação. Nomes, quantidades e versões da amostra servem apenas para exemplificar.

## Out of scope

- Ficam para outra decisão perfis diferentes por tarefa, estimativas de preço e escolha automática pelo consumo.
- Ficam fora novos provedores, edição livre de comandos, login, instalação ou atualização de CLIs, novas permissões e mudanças nas regras de limpeza ou intervenção em processos.
- Esforço mais alto pode aumentar tempo e consumo. O produto não promete economia, melhora da qualidade ou resposta dentro do prazo para todo modelo.

## User flows

1. **Primeira escolha.** Abrir Configurações → Revisão por IA, escolher Claude Code, selecionar um modelo e um nível compatível. Conferir o efeito sobre a reserva. Definir um modelo do Codex, ver a nova sequência e os parâmetros, salvar e reabrir. Inverter o principal deixa cada escolha com sua CLI.
2. **Recuperar a lista.** Depois de mudar de conta ou atualizar a CLI, pedir Atualizar modelos. Uma falha mostra como tentar novamente. Uma lista válida que já não contém a versão salva mantém o nome visível como indisponível. O dono pode atualizar outra vez, selecionar um substituto ou voltar ao padrão.
3. **Conferir o uso.** Iniciar uma revisão de disco ou observar a próxima consulta elegível da conselheira. O resultado identifica o provedor que respondeu, a razão de uma troca ou o motivo de continuar só com as regras. Alterar o formulário não dispara análise.
4. **Desligar e retomar.** Abrir a tela com Sem IA salvo não consulta nenhuma CLI. Escolher um provedor no rascunho volta a habilitar o catálogo e recupera as preferências. Só salvar reativa a IA para análises futuras. A chave da conselheira continua independente.

## Business Rules

| Rule | Statement | Kind | Applies to | Source |
|---|---|---|---|---|
| RULE-MS-01 | Descobrir capacidades não envia prompt de trabalho nem dados do disco ou de pressão. | invariant | CAP-MS-catalog | Briefing, Risks |
| RULE-MS-02 | Uma seleção pertence a uma CLI e identifica uma versão ou o padrão móvel. Um nível explícito exige suporte confirmado. | invariant | CAP-MS-choice | Briefing, Themes |
| RULE-MS-03 | O padrão do Monitor preserva o modelo da CLI com esforço baixo para Claude Code e ambos os padrões da CLI para Codex. | rule | CAP-MS-choice | Briefing, Proposed solution |
| RULE-MS-04 | Após falha de principal explícito, só uma reserva ligada com modelo explícito disponível pode ser tentada. Com principal no padrão, vale a política anterior. | invariant | CAP-MS-reserve | F1, explicit-backup |
| RULE-MS-05 | Cada análise usa um único prazo total, tenta cada provedor elegível no máximo uma vez e termina no primeiro resultado válido, cancelamento ou fim do prazo. | invariant | CAP-MS-reserve | Briefing, Risks |
| RULE-MS-06 | As preferências salvas valem nos dois usos. Sem IA no rascunho impede novas consultas de catálogo e, depois de salvo, impede novas análises. Não há substituição silenciosa de versão ou esforço nem ampliação de permissões. | invariant | CAP-MS-use | Briefing, Themes |
| RULE-MS-07 | A prévia reflete o rascunho. A gravação bem-sucedida publica os pares, ordem e prazo em conjunto. Cada análise mantém os ajustes do seu início, respeitando os cancelamentos já existentes. | invariant | feature-wide | Briefing, Themes |
| RULE-MS-08 | A ausência de campos em arquivo antigo conserva o padrão. Uma opção explícita inválida ou retirada nunca vira autorização para usar o padrão. | invariant | feature-wide | Briefing, Risks e decisão F1 |

## Decision Branches

| Branch | Condition | Expected behavior | AC |
|---|---|---|---|
| BR-MS-01 | O dono seleciona Sem IA | Ocultar ajustes inativos, preservar escolhas e usar regras locais. | AC-MS-04, AC-MS-16 |
| BR-MS-02 | Modelo sem níveis confirmados | Bloquear ajuste manual e explicar o uso do padrão do modelo. | AC-MS-05 |
| BR-MS-03 | Troca voluntária torna o esforço incompatível | Voltar ao padrão aplicável no rascunho e avisar antes de salvar. | AC-MS-06 |
| BR-MS-04 | Atualização falha ou retorna vazia | Mostrar o estado da CLI afetada, conservar a escolha e oferecer nova consulta. | AC-MS-03 |
| BR-MS-05 | Versão ou nível salvo deixa de ser oferecido | Sinalizar indisponibilidade e preservar o valor para recuperação. Sem substituição automática. | AC-MS-03, AC-MS-16 |
| BR-MS-06 | Principal responde com sucesso | Encerrar as tentativas sem consultar a reserva para análise. | AC-MS-13 |
| BR-MS-07 | Principal explícito falha e reserva ligada tem modelo explícito utilizável | Tentar a reserva com seu próprio esforço se restar tempo. | AC-MS-11 |
| BR-MS-08 | Principal explícito falha e reserva está no padrão, desligada ou indisponível | Seguir só com regras. Não há segunda chamada de análise. | AC-MS-11 |
| BR-MS-09 | Principal no padrão falha | Se habilitada e disponível, a reserva usa sua escolha, inclusive o padrão, dentro do tempo restante. | AC-MS-12 |
| BR-MS-10 | Cancelamento, prazo esgotado ou última tentativa inválida | Encerrar sem nova chamada. Manter as regras e descartar resposta tardia. | AC-MS-13 |
| BR-MS-11 | Gravação falha | Manter preferências em uso e o rascunho corrigível. | AC-MS-07 |
| BR-MS-12 | Conselheira desligada | Nenhuma chamada para pressão, sem desligar a revisão de disco. | AC-MS-15 |
| BR-MS-13 | O dono volta de Sem IA para um provedor antes de salvar | Oferecer a lista sem ativar análises. Descartar o rascunho preserva Sem IA. | AC-MS-04, AC-MS-16 |
| BR-MS-14 | A CLI devolve só parte das páginas ou a requisição foi substituída | Não concluir que um modelo sumiu. Prevalecem a resposta completa mais recente e a edição do dono. | AC-MS-02, AC-MS-03 |
| BR-MS-15 | O apelido de um modelo passa a apontar para outra versão | Conservar a versão explícita original. Se ela saiu do catálogo, aplicar a regra de indisponibilidade. | AC-MS-02, AC-MS-16 |
| BR-MS-16 | Uma escolha nova inválida chega à gravação ou o prazo sai da faixa | Apontar o problema, manter a edição e não alterar nenhuma preferência em uso. | AC-MS-07, AC-MS-09 |
| BR-MS-17 | Um arquivo antigo não contém as novas preferências | Preservar os ajustes existentes. Restaurar os padrões só altera o rascunho até salvar. | AC-MS-08 |
| BR-MS-18 | Uma nova escolha é salva entre a primeira tentativa e a reserva | A análise em curso mantém o par original da reserva e o prazo restante. A próxima análise usa o conjunto novo. | AC-MS-13, AC-MS-14, AC-MS-15 |
| BR-MS-19 | O dono desliga a conselheira, salva Sem IA ou o episódio acaba ou entra em emergência | Cancelar a consulta de pressão em curso e descartar qualquer retorno tardio. | AC-MS-15 |
| BR-MS-20 | A reserva responde com sucesso | Identificar quem respondeu e explicar a falha do principal nos próprios resultados de revisão e pressão. | AC-MS-14, AC-MS-15 |

## Acceptance Criteria

As evidências abaixo são exigências para a entrega. A verificação no aplicativo começa pela janela do Aioson OS Monitor no Windows, aberta pela bandeja ou por `npm run tauri dev`. A prévia HTML comprova a interação aprovada. Para reproduzir a decisão de consumo, manter a reserva ligada e escolher apenas o modelo principal. Induzir falha e observar zero análises na outra CLI. Em seguida definir modelo e esforço na reserva e repetir com tempo disponível. A única diferença de configuração é o par da reserva. A execução precisa de evidência na aplicação com as CLIs reais. Casos induzidos de falha podem usar respostas controladas em testes.

| AC | CAP | Observable behavior | Evidence |
|---|---|---|---|
| AC-MS-01 | CAP-MS-catalog | Com IA ativa, ao abrir Revisão por IA ou acionar `refresh-models`, ver carregamento e a lista da CLI correspondente sem prompt de análise, candidatos, processos ou credenciais em tela e logs. A consulta de uma CLI não bloqueia a outra, a edição dos demais campos ou a leitura de pressão. Uma CLI ausente ou sem resposta sai do carregamento com indicação de falha e opção de repetir. RULE-MS-01. | Teste de consulta e verificação no app com as duas CLIs instaladas. |
| AC-MS-02 | CAP-MS-catalog | A lista inclui as páginas disponíveis de modelos visíveis aptos a texto, sem duplicar apelidos que resolvem para a mesma versão. Quando a CLI informa a versão de um apelido, essa versão identifica a escolha explícita. Uma mudança no destino do apelido não migra a preferência. O padrão móvel continua identificado como tal. Nomes retornados aparecem como texto. Modos que alteram permissões ou duração ficam fora. | Teste com páginas, repetição, apelido, modelo oculto e texto especial. Conferência com as opções anunciadas pela CLI no contexto do Monitor. |
| AC-MS-03 | CAP-MS-catalog | Distinguir lista vazia, falha temporária, acesso negado e versão ou nível ausente de uma lista válida. Para uma CLI sem acesso, orientar a conferir o login nela e atualizar os modelos. Mostrar a escolha preservada, nova consulta e volta ao padrão. A chegada tardia de uma resposta não substitui a edição mais recente. Uma página parcial não comprova retirada. Só a consulta completa mais recente pode confirmar ausência ou retorno da opção. Reaparecendo a opção, ela volta a ser utilizável sem nova seleção. | Teste com retornos fora de ordem, falha de uma CLI e remoção seguida de retorno da escolha. |
| AC-MS-04 | CAP-MS-choice | Em `choose-provider`, alternar Claude Code, Codex e Sem IA. Inverter principal e reserva preserva cada par no rascunho. Desligar a reserva oculta seus campos. Sem IA oculta ambos e desativa a atualização. Reativar no formulário recupera as escolhas, inclusive após salvar e reabrir, e libera a consulta da lista antes de salvar. Sair sem salvar descarta as mudanças de IA. | Teste dirigindo o formulário e reabertura na janela real. |
| AC-MS-05 | CAP-MS-choice | Em `choose-model` e `choose-effort`, escolher um modelo específico oferece o padrão desse modelo e somente os níveis de raciocínio anunciados e utilizáveis. Sem níveis confirmados, o ajuste manual fica desabilitado com explicação e a chamada não força um nível. A ajuda informa o possível custo em tempo e tokens. RULE-MS-02. | Teste com modelos de níveis diferentes e um sem níveis. Verificar a ausência do esforço manual na chamada. |
| AC-MS-06 | CAP-MS-choice | Ao trocar voluntariamente o modelo dentro da mesma CLI, manter esforço compatível. Se incompatível, mostrar o padrão aplicável e avisar antes de salvar. Só uma ação do dono altera o rascunho. Uma atualização da lista não substitui seleção explícita. RULE-MS-02. | Teste de troca de modelo com e sem o nível anterior, seguido de atualização da lista. |
| AC-MS-07 | CAP-MS-choice | Em `save-settings`, salvar aplica os dois pares, principal, reserva e prazo juntos. Reabrir o Monitor recupera os valores. Em falha, mostrar o erro e manter o estado anterior em uso e a edição disponível para repetir. Recusar nova combinação inválida também na gravação. Uma escolha antiga indisponível e inalterada não impede salvar outra configuração, nem se perde nessa gravação. RULE-MS-07. | Teste de persistência, falha e nova tentativa, inclusive envio inválido fora do formulário. Verificar reinício do app. |
| AC-MS-08 | CAP-MS-choice | Abrir configurações anteriores sem os novos campos preserva provedor, reserva, prazo e chamadas originais. Em `reset-defaults`, restaurar no rascunho Claude Code, reserva ligada, 120 segundos e Padrão do monitor nas duas CLIs. Só salvar efetiva a mudança. Claude Code usa esforço baixo e Codex mantém seus padrões. RULE-MS-03 e RULE-MS-08. | Teste com arquivo anterior, restauração, descarte e gravação. Comparação dos parâmetros antes e depois. |
| AC-MS-09 | CAP-MS-choice | O prazo em segundos aceita até três dígitos inteiros. Digitação e colagem descartam os demais caracteres. Ao sair do campo ou salvar, vazio, 29 e 601 exibem erro associado ao campo e impedem gravar. 30 e 600 são aceitos. | Teste de digitação, colagem, limites e validação da gravação. |
| AC-MS-10 | CAP-MS-reserve | Em `configure-fallback` e `preview-attempts`, cada alteração mostra em ordem os provedores elegíveis, modelo, esforço, parâmetros solicitados e saída por regras. Para principal explícito e reserva no padrão, exibir junto à reserva que falta escolher modelo e omitir a segunda tentativa da sequência. Para uma opção explícita sabidamente ausente, mostrar a indisponibilidade sem apresentá-la como chamada executável. Após salvar, Configurações de pressão mostra a mesma ordem elegível. RULE-MS-04 e RULE-MS-07. | Teste nas duas telas e comparação da prévia com as chamadas correspondentes. |
| AC-MS-11 | CAP-MS-reserve | F1, `explicit-backup`. Se falhar ou faltar o principal explícito, uma reserva ligada, disponível e com modelo escolhido recebe seu próprio par dentro do prazo restante. Se estiver no padrão, desligada ou indisponível, há zero chamadas de análise à reserva e o resultado explica o uso das regras. Vale em ambas as ordens, no disco e na pressão. RULE-MS-04. | Teste das duas ordens com registro de tentativas, motivo e ausência de chamada indevida nos dois usos. |
| AC-MS-12 | CAP-MS-reserve | Se o principal estiver no Padrão do monitor e falhar, uma reserva habilitada e disponível ainda pode usar o próprio padrão. Se tiver escolha explícita, respeitar esse par. Desligada, nunca é tentada. RULE-MS-03 e RULE-MS-04. | Teste de compatibilidade com arquivo antigo e com reserva personalizada. |
| AC-MS-13 | CAP-MS-reserve | A primeira resposta válida encerra a sequência. Falha ou resposta inválida só permite a próxima tentativa elegível. O prazo é contado uma vez, sem reinício. Cancelamento ou esgotamento impede novas tentativas e respostas tardias não alteram o resultado. Nenhum provedor recebe duas tentativas na mesma análise. Salvar outro par durante a primeira tentativa não muda a reserva dessa análise. RULE-MS-05 e RULE-MS-07. | Teste de ordem e tempo com sucesso inicial, atraso, cancelamento, resposta inválida e falha da reserva. |
| AC-MS-14 | CAP-MS-use | Ao iniciar ou repetir a revisão do disco, a chamada usa o modelo e esforço salvos para o provedor tentado. Ao salvar outra escolha de modelo ou esforço durante a análise, a revisão em curso conserva a ordem, os pares e o prazo iniciais. A próxima usa os novos valores. O resultado mostra quem respondeu e o motivo de eventual troca ou uso de regras. RULE-MS-06. | Teste de revisão e repetição. No app, salvar, iniciar revisão e comparar os parâmetros reais e o resultado com a prévia. |
| AC-MS-15 | CAP-MS-use | Uma consulta elegível da conselheira usa as mesmas preferências salvas no início daquela análise, inclusive a reserva, e identifica quem respondeu, o motivo de eventual troca ou a razão de ficar só nas regras, sem dados brutos da CLI. Manter no máximo uma consulta por episódio, limites de pressão e cancelamento ao desligar a conselheira, salvar Sem IA, entrar em emergência ou encerrar o episódio. Editar ou salvar não inicia outra consulta. Desligada, a conselheira não interfere na revisão do disco. RULE-MS-06. | Teste de episódio, alternância e cancelamento. Verificar no fluxo real de pressão a origem da orientação e os parâmetros solicitados. |
| AC-MS-16 | CAP-MS-use | Com Sem IA salvo, não iniciar análises. Com Sem IA no formulário, não consultar modelos nem aplicar respostas atrasadas. Falha temporária ou catálogo incompleto conserva o último par válido sem autorizar substituição. Uma análise pode solicitar esse par exato enquanto não houver retirada confirmada. Se o par estiver inválido, comprovadamente ausente ou for recusado, pular ou encerrar a tentativa e aplicar a política de reserva, sem remover os parâmetros explícitos para repetir a chamada. Preservar isolamento, dados mínimos e validação das respostas. A revisão nunca autoriza exclusões por conta própria e a conselheira continua limitada às ações já permitidas e validadas pelo Monitor. RULE-MS-01, RULE-MS-06 e RULE-MS-08. | Teste de chamadas ausentes, seleção recusada e conservação das restrições nas duas CLIs. Inspeção dos dados enviados. Distinguir arquivo antigo de preferência explícita corrompida. |
| AC-MS-17 | CAP-MS-choice | Usar o formulário por teclado com foco visível, rótulos distintos para principal e reserva, mensagens perceptíveis e erros associados. Alternar português e inglês preserva o rascunho. Nos dois temas, manter legibilidade sem cortes na janela estreita ou larga, fontes locais e alternativas legíveis. Respeitar movimento reduzido. | Teste de teclado, nomes acessíveis e idioma. Inspeção visual em ambas as larguras, temas e movimento reduzido. |

## Success metrics

Para cada versão candidata, comparar as escolhas salvas com os parâmetros observados nos dois usos, incluindo a inversão da ordem. A entrega passa quando todas as combinações verificadas respeitam a seleção e a sequência prevista, com **zero chamadas à reserva sem autorização** e **zero prompts de análise para atualizar listas**. Reabrir o aplicativo deve reproduzir os valores salvos, inclusive em uma instalação anterior. Medir pelos testes e pela verificação local da versão, sem nova telemetria.

## Prototype contract

- status: current
- feature: ai-model-selection
- prototype: .aioson/briefings/ai-model-selection/prototype.html
- manifest: .aioson/briefings/ai-model-selection/prototype-manifest.md
- identity: .aioson/context/identity.md

O protótipo aprovado em 12/12/2026 rege a seção Revisão por IA e a ordem das tentativas. As oito interações são `choose-provider`, `choose-model`, `choose-effort`, `refresh-models`, `configure-fallback`, `preview-attempts`, `save-settings` e `reset-defaults`. Os estados de carregamento, lista vazia, falha, modelo ausente, nível indisponível e sucesso devem ser alcançáveis com dados reais.

**Desvios aprovados.** Nenhum. Conforme o manifesto, o guia da prévia, o seletor de cenários, a simulação de falha e o seletor de tema da demonstração servem à inspeção. O app conserva a navegação e os controles gerais existentes, mostra os parâmetros reais e grava em disco. O recarregamento que descarta tudo é exclusivo da demonstração.

## Visual identity

A identidade compartilhada em `.aioson/context/identity.md` rege os temas tinta e porcelana, o destaque de seleção em zinco, a tipografia e o movimento. A tela mantém o padrão visual de Configurações. A ordem e as mensagens devem comunicar elegibilidade também sem depender da cor.

## Open questions

Não há questões bloqueadoras. A única decisão de consumo foi resolvida pelo dono. Resta verificar na entrega se o catálogo e a execução no contexto real do Monitor correspondem à mesma instalação e se o resultado dos dois usos respeita a escolha após reinício. A amostra local e a prévia não provam essa integração.
