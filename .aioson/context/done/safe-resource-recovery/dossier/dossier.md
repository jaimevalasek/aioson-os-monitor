---
feature_slug: safe-resource-recovery
schema_version: "1.2"
created_by: dossier-init
created_at: 2026-12-13T01:07:36.321Z
status: active
classification: SMALL
last_updated_by: dossier-init
last_updated_at: 2026-12-13T01:07:36.321Z
---
## Why


**Durante o trabalho**, quando o computador fica sob pressão e estou ocupado, quero que o Monitor recupere memória por conta própria e me diga o que conseguiu fazer. Se o maior consumidor ficou fora das regras, preciso saber disso antes de decidir se vale interromper alguma coisa.

**Ao limpar o disco**, quando marco vários itens de projetos diferentes, quero distinguir o que consigo repor do que posso perder. Uma etiqueta de “regenerável” sozinha não explica se o projeto está em uso, se há alterações locais, quanto custa reinstalar nem se vou precisar de um log amanhã. Hoje a pessoa precisa juntar essas pistas por conta própria.

A hipótese de valor cai se o novo alívio só mudar o pico exibido ou se a conversa levar a mais escolhas incorretas do que a lista atual.

## What


**Direção recomendada para testar.** Combinar uma política local de alívio mais proativa com uma conversa na própria tela. O Monitor mede e executa dentro das permissões vigentes. A IA consulta o aplicativo, explica os resultados e prepara ações conferíveis. A [opção B](solution-options.md) compara essa experiência com orientação apenas verbal e com delegação de rotinas. As escolhas são exploratórias.

### Quando falta memória

1. Identificar o sinal que iniciou o episódio e separar crescimento, consumo atual e atividade. Mostrar quanto está em trabalhos elegíveis, protegidos e fora do alcance atual. Não atribuir uma elevação de commit a uma pasta do disco.
2. Testar intervenção mais cedo quando o crescimento se sustenta. A primeira hipótese é conter novos picos de trabalhos concorrentes com medidas reversíveis já permitidas. Em paralelo, investigar quais consumidores oferecem uma ação própria de devolver memória ociosa sem perder estado. Exigir comprovação por ferramenta antes de automatizar. Frear ou pausar, por si só, não conta como memória recuperada.
3. Medir de novo após cada tentativa. Se a pressão ceder, parar. Se persistir, avançar apenas para a próxima ação permitida, com espera e limite por episódio. Revalidar identidade, atividade, proteção, modo e leitura atual. Preservar “Nunca tocar”, retomada, cancelamento e recuperação após falha. Sem alvo permitido, registrar o impedimento e oferecer revisão em Saúde.
4. Com a janela fechada ou o harness indisponível, manter o laço local. Na emergência, interromper as consultas de IA e preservar o fluxo existente. Ao voltar, mostrar o motivo, ações realizadas ou recusadas, variação de RAM física, commit e duração do efeito. Separar “evitou crescimento”, “queda observada” e “sem medição”. Não prometer uma quantidade de GB.

A hipótese conservadora mantém os limites atuais para encerrar processos e apagar arquivos automaticamente até que o dono defina a ampliação. Nenhuma permissão nova decorre da conversa.

### Quando a pessoa pergunta sobre a seleção

Abrir “Perguntar ao Monitor” junto à lista, mantendo os arquivos à vista. Identificar quantidade efetiva, tamanho estimado, itens ocultos fora da pergunta e configuração de IA em uso. Em Saúde, vincular a conversa ao episódio. Permitir perguntas seguintes como “por que esse ficou de fora?” e “qual vale a pena se eu estiver sem internet?”.

**Exemplo ilustrativo de resposta para uma seleção mista**

> Dos três itens, eu revisaria só o cache de build de 2 GB para limpeza agora. A ferramenta está fechada e a regra o identifica como saída gerada. A próxima compilação pode demorar mais. Eu manteria o node_modules porque há um servidor usando o projeto. Também manteria o log de hoje porque ainda pode explicar a falha. Quer ver como ficaria a seleção com só o cache?

Oferecer **Comparar seleção**. Mostrar cada inclusão ou retirada, motivo, espaço estimado e custo de recomposição. Aplicar apenas as marcas aceitas e permitir desfazer antes da confirmação. Uma sugestão de fora da seleção inicial exige inclusão explícita. A exclusão segue o fluxo “Revisar e confirmar”, que mostra o destino de cada item, distingue quarentena de remoção definitiva e revalida o lote. Responder “sim” no chat não confirma uma exclusão. Ao fim, separar itens concluídos, pulados e falhos, variação observada no espaço livre e restauração disponível.

| Caso | O que o Monitor procuraria | Orientação proposta |
|---|---|---|
| node_modules | Projeto com package.json, gerenciador, arquivo de versões travadas, atividade, indícios de alterações e disponibilidade das dependências | Explicar como reinstalar com o gerenciador identificado e o custo de baixar de novo. Preservar se em uso ou sem evidência suficiente |
| vendor | Origem da pasta, por exemplo manifesto e versões do Composer, divergências locais e possibilidade de reconstrução | O catálogo atual não tem regra genérica para vendor. Se alguém perguntar por ela, explicar o limite. Estudar reconhecimento específico antes de oferecer limpeza |
| Logs | Aplicativo de origem, gravação atual, rotação, retenção e possível uso diagnóstico | Separar cópias antigas dispensáveis de registros únicos. Não prometer recriar o histórico |
| Cache e saídas de build | Regra exata, ferramenta aberta, compartilhamento e custo de recomputar | Priorizar ganho útil com baixo custo de reposição. Manter dados de sessão, credenciais e conteúdo desconhecido fora da proposta |
| Arquivo protegido, ativo ou ambíguo | Proteção local, projeto ativo, leitura vencida, vínculo ou informação ausente | Explicar o bloqueio localmente ou indicar o que falta verificar. Não enviar protegidos ao modelo nem afrouxar proteções |

### Como a IA interage com o Monitor

Propor consultas internas com finalidade e argumentos definidos. Por exemplo, pedir os candidatos da seleção, consultar atividade e proteção local, conferir sinais de reconstrução, consultar a pressão ou simular o lote. O núcleo resolve identificadores da análise atual, valida cada pedido e devolve só o resultado necessário. A IA pode pedir uma segunda consulta e corrigir a resposta. Exibir o que foi consultado e o que não foi possível verificar. Limitar rodadas, tempo e tamanho. Não executar texto livre, instruções encontradas em nomes ou logs, scripts de projeto nem comandos fornecidos pela resposta.

Reutilizar as preferências atuais e mostrar quem respondeu, inclusive a reserva quando habilitada. Antes de enviar, deixar claro quais metadados e texto da pergunta vão ao provedor. Propor identificadores locais, nomes reduzidos e resultados de verificações, sem conteúdo de arquivos, segredos ou linha de comando completa. Começar com conversa temporária, cancelável e apagável. Distinguir apagar a conversa local dos registros de ações e do tratamento pelo provedor.

### Estados para validar no protótipo

| Situação | Comportamento observável proposto |
|---|---|
| Sem seleção ou pergunta vazia | Indicar como iniciar a varredura, marcar itens ou perguntar sobre Saúde. Bloquear envio vazio |
| Consulta longa, grande ou parcial | Exibir progresso, permitir cancelar e identificar itens não avaliados. Nunca extrapolar uma amostra para o lote inteiro |
| Mudou a seleção, filtro, varredura, modelo ou episódio | Invalidar ações antigas e oferecer nova análise. Uma resposta atrasada não mexe em marcas nem em confirmação aberta |
| IA desligada, falha ou limite de uso | Informar o motivo sem saída bruta da CLI, preservar regras e revisão manual. Repetir análise sem repetir execução |
| Teclado, janela estreita e idioma | Preservar contexto, devolver foco à linha, anunciar progresso e risco em texto, respeitar movimento reduzido e conferir pt-BR e inglês |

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

_(22 older Agent Trail entries, 2026-12-13 to 2026-12-13, are in [dossier-trail-archive.md](dossier-trail-archive.md); phases they name: 1, 2, 3, 4, 5. Read it for an earlier phase's evidence, verdict or decision.)_

<!-- sha256:126b5e68b3d72b7e837810ccecca24cda5269b635e84019db7cc308981e784f0 -->
**2026-12-13T20:12:37.121Z** | @validator | _Agent Trail_

Validação aprovada. overall_score=1, ready_for_done_gate=true. Nenhuma falha nos cinco critérios.

<!-- sha256:aa7c6a7e1129b927b228f29f2553449a15d6bb63e1643822ca5d0bbfb2e5cad7 -->
**2026-12-14T16:43:36.086Z** | @qa | _Agent Trail_

QA reprovou AC-SR-05 em release isolada: prioridade Normal confirmada antes do freio, BelowNormal após reabertura, EcoQoS restaurado. Pacote reproduzível em qa-report-safe-resource-recovery.md; fluxo abriu correção Dev. Lote, restauração, descoberta, chat Codex e alívio de RAM com controle passaram.

<!-- sha256:5fccf562b8f33e576269d043da9e377341f902b5a58cee0462972d55b002c766 -->
**2026-12-14T16:44:43.416Z** | @qa | _Agent Trail_

Diagnóstico adicional de AC-SR-05: a repetição instrumentada gravou prioridade original Normal no diário, registrou restoredOnStart e passou. A falha anterior com início Normal confirmado continua registrada como intermitente. O ciclo de correção Dev permanece aberto.

<!-- sha256:7ff224bdc46265fb64dcaa0be54f651a579a930fa014ef998e899dec910048e4 -->
**2026-12-14T16:48:45.898Z** | @dev | _Agent Trail_

Correção AC-SR-05 e AC-PG-17. Uma prova com a árvore de teste existente mostrou processo de amostra Normal que passou a BelowNormal sem abrir a release de teste. O diário da instância instalada registrou o mesmo PID e nível preventive. O shell de execução é descendente do Play real. Escopo de escrita: tests/e2e/fake-play-tree.mjs e tests/e2e/pressure.spec.ts. Verificar retorno da prioridade no executável de release e ausência do PID amostral no diário da instância instalada.

<!-- sha256:b58f2ade16ed8fde50f33943e9e2c744c43198a3aeeaa1e41b1ca6c0eedcfa8b -->
**2026-12-14T16:56:01.166Z** | @dev | _Agent Trail_

Correção AC-SR-05/AC-PG-17 na infraestrutura de testes. Antes, com a release de teste fechada, o diário da instância instalada continha o PID descartável em freio preventivo e o Windows mostrou Normal para BelowNormal. Depois de iniciar a amostra fora da árvore do Play real, a prioridade permaneceu Normal sem entrada no diário instalado. A release restaurou prioridade e EcoQoS em três repetições do cenário. Os cenários 1 e 3 passaram em duas repetições cada. 51 testes Rust e npm run check passaram. A amostra incluindo o processo órfão saiu quando seu executor encerrou. Portas e dados da instalação preservados. Gate C desatualizado: o contexto revisado coincide byte a byte ao recompor somente a versão 1.91.3; a versão atual é 1.92.0 e os hashes do PRD e demais autoridades coincidem.

<!-- sha256:b981799180ce2469649f4468cfc691d3fb7d306786be7d2e231836aa25c78cde -->
**2026-12-14T17:02:23.563Z** | @dev | _Agent Trail_

O contrato de execução passou em 5/5: checagem Svelte, rebuild, migração de preferência, boot e quatro fluxos de release. O ensaio cooperativo preservou o hash e recuperou 1807966208 bytes aos 60 s ante 435171328 bytes no controle. A suíte Rust e 341 testes de interface passaram. A carga temporária foi liberada.

<!-- sha256:d4d254cfebcff08fc16bf52615de5fd1bf4dda1ed5169650b88ae7195d493fbe -->
**2026-12-14T17:11:18.963Z** | @dev | _Agent Trail_

Handoff DEV registrado: o contrato estrito passou 5/5, o ciclo de correção foi resolvido e encaminhado para QA. A consulta do fluxo oficial ainda pede Sheldon porque a aprovação do PRD usa o contexto da versão 1.91.3. Renovar a revisão da versão 1.92.0 antes da aprovação independente.

<!-- sha256:dddc389b298ce4d37b99fd879821a7e7b255a2638d9f4ddc3690379635d95430 -->
**2026-12-14T17:18:59.451Z** | @sheldon | _Agent Trail_

Revisão renovada após atualização do AIOSON de 1.91.3 para 1.92.0, sem nenhuma edição no PRD (hash 8f66ad74 mantido; plano e QA continuam vinculados). O único delta do pacote foi aioson_version em project.context.md, confirmado por reconstrução. Contratos 1.92.0 limpos: 6/6 promessas, 8 CAP, 34 AC, 8 regras, 20 ramos, protótipo 8/8. A falha intermitente em AC-SR-05 e as linhas PENDING do QA são lacunas de verificação, não de especificação. Oportunidade: sobras de agentes em %TEMP% e worktrees abandonadas (OBS-b493a6), adiada para @product. Desvios de protótipo: nenhum novo. Risco: o QA ainda precisa repetir AC-SR-05 na release isolada e autenticar o Claude Code para AC-SR-12. Gate C: PASS.

<!-- sha256:cf639145632c171068bcb33cca7cbbefa88d7b7ad2e02617965a250d8c8a94da -->
**2026-12-14T19:34:00.080Z** | @qa | _Agent Trail_

QA verdict: pass. AC-SR-05: falha anterior reproduzida como freio preventivo da instância instalada sobre amostra iniciada dentro do Play real; com a árvore isolada, a reabertura restaurou Normal sem EcoQoS em 3/3. CAP/AC: 34/34 PASS, com os 21 pendentes observados na release por roteiros independentes (test-results/qa-recheck-20261214), CLI substituta que registra o prompt e sessão real com Codex e Claude Code. Pressão com carga incompressível: antecipação só em atenção, sem IA automática, desfazer não reaplicado no crítico, emergência cancela a consulta. Devolução cooperativa: segunda repetição com controle +7 MB e devolução +1,24 GB aos 60 s; a primeira teve ruído fora do alcance. Gate D aprovado. Ressalvas não bloqueantes: OBS-774a5f (unread repetido trava a Revisão quando ProgramFiles e ProgramFiles(x86) coincidem, como no scanProfile) e alcance da devolução limitado a trabalhos Pillow com o adaptador.

## Revision Requests

_(vazio — populado a partir da Phase 2)_
