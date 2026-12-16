---
slug: safe-resource-recovery
created_at: 2026-12-12
updated_at: 2026-12-12
source_plans: ["conversational"]
---

# Monitor — Liberar mais memória sozinho e ajudar a decidir o que limpar

## Context

O dono relata que o Monitor já alivia a memória em alguns casos, mas ainda exige atenção demais. Em conversa com um usuário surgiu outra necessidade. Diante de uma lista de arquivos, ele quer perguntar ao próprio Monitor o que pode remover, usando o harness já escolhido. O exemplo é direto. “Esses arquivos que selecionei posso deletar sem medo?”

Hoje o aplicativo Windows tem duas entradas úteis para essa conversa.

- **Saúde.** O núcleo compara o uso da RAM física e o percentual de memória comprometida em relação ao limite. O maior orienta a pressão. A escada atua sobre trabalhos reconhecidos, em especial do Play. Já existem freio, pausa, tratamento de trabalhos esquecidos, modo ausente e emergência. A IA conselheira tem ações delimitadas e a emergência tem precedência.
- **Revisão.** A varredura classifica itens e a IA revisa grupos por metadados. O lote manual usa os itens visíveis, marcados e selecionáveis. A limpeza automática opcional tem regras próprias de elegibilidade. O catálogo estendido continua fora dela por decisão anterior. A seleção de provedor, modelo, esforço e reserva já serve ao disco e à pressão. As chamadas atuais não concedem um terminal à IA.

A evidência é o relato e a leitura do projeto. Falta observar episódios reais para saber se o limite está nos gatilhos, na falta de alvos elegíveis ou no efeito das ações.

## Problem

**Durante o trabalho**, quando o computador fica sob pressão e estou ocupado, quero que o Monitor recupere memória por conta própria e me diga o que conseguiu fazer. Se o maior consumidor ficou fora das regras, preciso saber disso antes de decidir se vale interromper alguma coisa.

**Ao limpar o disco**, quando marco vários itens de projetos diferentes, quero distinguir o que consigo repor do que posso perder. Uma etiqueta de “regenerável” sozinha não explica se o projeto está em uso, se há alterações locais, quanto custa reinstalar nem se vou precisar de um log amanhã. Hoje a pessoa precisa juntar essas pistas por conta própria.

A hipótese de valor cai se o novo alívio só mudar o pico exibido ou se a conversa levar a mais escolhas incorretas do que a lista atual.

## Proposed solution

**Direção escolhida na revisão.** Combinar uma política local de alívio mais proativa com uma conversa na própria tela. O Monitor mede e executa dentro das permissões vigentes. A IA consulta o aplicativo, explica os resultados e prepara ações conferíveis. A [opção B](solution-options.md) compara essa experiência com orientação apenas verbal e com delegação de rotinas. O recorte escolhido é comparar e aplicar as marcas antes de confirmar o lote.

### Quando falta memória

1. Identificar o sinal que iniciou o episódio e separar crescimento, consumo atual e atividade. Mostrar quanto está em trabalhos elegíveis, protegidos e fora do alcance atual. Não atribuir uma elevação de commit a uma pasta do disco.
2. Testar intervenção mais cedo quando o crescimento se sustenta. A primeira hipótese é conter novos picos de trabalhos concorrentes com medidas reversíveis já permitidas. Em paralelo, investigar quais consumidores oferecem uma ação própria de devolver memória ociosa sem perder estado. Exigir comprovação por ferramenta antes de automatizar. Frear ou pausar, por si só, não conta como memória recuperada.
3. Medir de novo após cada tentativa. Se a pressão ceder, parar. Se persistir, avançar apenas para a próxima ação permitida, com espera e limite por episódio. Revalidar identidade, atividade, proteção, modo e leitura atual. Preservar “Nunca tocar”, retomada, cancelamento e recuperação após falha. Sem alvo permitido, registrar o impedimento e oferecer revisão em Saúde.
4. Com a janela fechada ou o harness indisponível, manter o laço local. Na emergência, interromper as consultas de IA e preservar o fluxo existente. Ao voltar, mostrar o motivo, ações realizadas ou recusadas, variação de RAM física, commit e duração do efeito. Separar “evitou crescimento”, “queda observada” e “sem medição”. Não prometer uma quantidade de GB.

O foco é aliviar a RAM do computador e recuperar espaço no C:, onde está instalado o Windows. Antecipar o freio e liberar memória ociosa apenas por mecanismos próprios já validados para cada ferramenta. Preservar as regras existentes de pausa, encerramento, modo ausente e emergência. A conversa não concede novas permissões.

No C:, ampliar a identificação de arquivos antigos em AppData, nas pastas de usuários e nas de programas. Apresentar na Revisão o tamanho, a última alteração, o aplicativo de origem quando conhecido e os sinais de uso. Idade sozinha não prova abandono. Explicar limites de acesso e preservar arquivos pessoais, componentes instalados e itens de origem incerta. Manter as regras e preferências atuais de limpeza automática. Novos achados só podem entrar em um lote manual após validação por regra e confirmação do usuário.

### Quando a pessoa pergunta sobre a seleção

Abrir “Perguntar ao Monitor” junto à lista, mantendo os arquivos à vista. Identificar quantidade efetiva, tamanho estimado, itens ocultos fora da pergunta e configuração de IA em uso. Em Saúde, vincular a conversa ao episódio. Permitir perguntas seguintes como “por que esse ficou de fora?” e “qual vale a pena se eu estiver sem internet?”.

**Exemplo ilustrativo de resposta para uma seleção mista**

> Dos três itens, eu revisaria só o cache de build de 2 GB para limpeza agora. A ferramenta está fechada e a regra o identifica como saída gerada. A próxima compilação pode demorar mais. Eu manteria o node_modules porque há um servidor usando o projeto. Também manteria o log de hoje porque ainda pode explicar a falha. Quer ver como ficaria a seleção com só o cache?

Oferecer **Comparar seleção**. Mostrar cada inclusão ou retirada, motivo, tamanho marcado, ganho imediato estimado sem contar a quarentena e custo de recomposição. Aplicar apenas as marcas aceitas e permitir desfazer antes da confirmação. Uma sugestão de fora da seleção inicial exige inclusão explícita. A exclusão segue o fluxo “Revisar e confirmar”, que mostra o destino de cada item, distingue quarentena de remoção definitiva e revalida o lote. Responder “sim” no chat não confirma uma exclusão. Ao fim, separar itens concluídos, pulados e falhos, variação observada no espaço livre e restauração disponível.

| Caso | O que o Monitor procuraria | Orientação proposta |
|---|---|---|
| node_modules | Projeto com package.json, gerenciador, arquivo de versões travadas, atividade, indícios de alterações e disponibilidade das dependências | Explicar como reinstalar com o gerenciador identificado e o custo de baixar de novo. Preservar se em uso ou sem evidência suficiente |
| vendor | Origem da pasta, versões e possíveis alterações locais | Explicar por que o nome não comprova que a pasta pode ser reconstruída. Manter vendor fora do lote nesta versão |
| Logs | Aplicativo de origem, gravação atual, rotação, retenção e possível uso diagnóstico | Separar cópias antigas dispensáveis de registros únicos. Não prometer recriar o histórico |
| Cache e saídas de build | Regra exata, ferramenta aberta, compartilhamento e custo de recomputar | Priorizar ganho útil com baixo custo de reposição. Manter dados de sessão, credenciais e conteúdo desconhecido fora da proposta |
| Arquivo protegido, ativo ou ambíguo | Proteção local, projeto ativo, leitura vencida, vínculo ou informação ausente | Explicar o bloqueio localmente ou indicar o que falta verificar. Não enviar protegidos ao modelo nem afrouxar proteções |

### Como a IA interage com o Monitor

Propor consultas internas com finalidade e argumentos definidos. Por exemplo, pedir os candidatos da seleção, consultar atividade e proteção local, conferir sinais de reconstrução, consultar a pressão ou simular o lote. O núcleo resolve identificadores da análise atual, valida cada pedido e devolve só o resultado necessário. A IA pode pedir uma segunda consulta e corrigir a resposta. Exibir o que foi consultado e o que não foi possível verificar. Limitar rodadas, tempo e tamanho. Não executar texto livre, instruções encontradas em nomes ou logs, scripts de projeto nem comandos fornecidos pela resposta.

Reutilizar as preferências atuais e mostrar quem respondeu, inclusive a reserva quando habilitada. Antes de enviar, deixar claro quais metadados e texto da pergunta vão ao provedor. Acompanham a pergunta apenas identificadores temporários, tamanhos, regras e sinais de uso e reconstrução. O Monitor associa os resultados aos nomes e caminhos localmente. Não anexar caminhos reais, conteúdo de arquivos, segredos ou linhas de comando completas. Começar com conversa temporária, cancelável e apagável. Distinguir apagar a conversa local dos registros de ações e do tratamento pelo provedor.

### Estados para validar no protótipo

| Situação | Comportamento observável proposto |
|---|---|
| Sem seleção ou pergunta vazia | Indicar como iniciar a varredura, marcar itens ou perguntar sobre Saúde. Bloquear envio vazio |
| Consulta longa, grande ou parcial | Exibir progresso, permitir cancelar e identificar itens não avaliados. Nunca extrapolar uma amostra para o lote inteiro |
| Mudou a seleção, filtro, varredura, modelo ou episódio | Invalidar ações antigas e oferecer nova análise. Uma resposta atrasada não mexe em marcas nem em confirmação aberta |
| IA desligada, falha ou limite de uso | Informar o motivo sem saída bruta da CLI, preservar regras e revisão manual. Repetir análise sem repetir execução |
| Teclado, janela estreita e idioma | Preservar contexto, devolver foco à linha, anunciar progresso e risco em texto, respeitar movimento reduzido e conferir pt-BR e inglês |

## Themes

1. **Alívio autônomo.** Ganho sustentado de RAM e tempo sob pressão com o mínimo de interrupções.
2. **Conversa contextual.** Uma pergunta pode levar a várias verificações e a uma decisão explicável sobre o conjunto certo.
3. **Limpeza e recuperação.** Separar o dispensável do reconstruível, preservar dúvidas e expor o custo de desfazer ou reinstalar. Explicar o risco de vendor e deixá-la fora da limpeza nesta versão.

O primeiro recorte proposto combina um episódio observável em Saúde e uma seleção mista em Revisão. O [mapa de exploração](expansion-scout.md) prioriza comparar marcas e explicar por que o alívio parou. Ficam para depois a simulação de políticas e o histórico permanente de conversas.

## Risks

| Risco | Como confrontar |
|---|---|
| Valor | Uma queda breve pode mascarar retorno imediato da pressão. Comparar episódios equivalentes incluindo tempo de conclusão do trabalho |
| Uso | Um “pode apagar” genérico induz confiança excessiva. Testar uma seleção com um item valioso escondido entre candidatos fáceis |
| Viabilidade técnica | O maior consumidor pode estar fora do alcance da escada. Medir cobertura antes de propor novas permissões |
| Perda de dados | Projeto reaberto, log único ou cópia alterada podem invalidar a avaliação. Revalidar cada alvo e preferir manter na dúvida |
| Privacidade e custo | Perguntas podem revelar caminhos, consumir cota e agravar a pressão. Minimizar contexto, limitar chamadas e permitir parar |
| Inação | O usuário segue interrompendo trabalho para investigar uso de RAM ou remove arquivos importantes por tentativa e erro |

## Identified gaps

- **Resultado.** Falta uma linha de base. Engenharia e QA podem comparar a política atual e a candidata sob a mesma carga, registrando RAM física disponível antes, após a ação e após uma janela sustentada, commit, tempo acima do limite, retorno da pressão e interrupções. O dono define o ganho que vale a troca. Espaço de disco fica em medida separada. Em Saúde, mostrar por episódio a RAM física e o commit antes e depois, a duração do efeito, recusas e por que o Monitor parou. Diferenciar ausência de queda de ausência de medição.
- **Confiança.** Comparar lista atual e conversa com casos de teste conhecidos. Contar escolhas erradas, itens não avaliados, tempo de decisão e necessidade de reinstalação. Qualquer ação fora da permissão ou inclusão indevida de protegido invalida a proposta.
- **Integração.** O provedor atual opera sem ferramentas livres. Engenharia precisa validar consultas mediadas, cancelamento e custo com os harnesses disponíveis. A existência de um manifesto não demonstra recuperação completa. Conferir que o chat envia apenas os sinais mínimos também ao provedor de reserva e mantém a conversa temporária.
- **Decisão e operação.** O dono escolhe os limites e aceita o risco. Produto delimita o recorte. Engenharia mantém verificações por ferramenta e QA confronta regressões. Configurações existentes devem sobreviver à atualização sem novas autorizações implícitas.
- **Interface.** O protótipo próprio demonstra seleção mista, resposta vencida e episódio sem alvo. Falta validar a cobertura dos arquivos antigos em AppData e nas pastas de usuários e programas. O catálogo atual já verifica locais específicos. As restrições de raízes extras em src-tauri/src/scan/locations.rs continuam valendo.

## Sources

Conversa de 12/12/2026, relato do dono que inclui uma sugestão de outro usuário. Evidência local consultada no estado da área de trabalho, sem pesquisa externa nova ou teste de execução.

- Produto e integração — `src-tauri/tauri.conf.json`, `src-tauri/src/lib.rs`, `src-tauri/src/ai/{selection,service,provider,payload}.rs`.
- Pressão — `src-tauri/src/pressure/{sampler,trees,ladder,relief,emergency,advisor,advice,journal,autoclean}.rs` e `src-tauri/tests/pressure_{ladder,advisor,autoclean}.rs`. A pesquisa local `researchs/windows-process-pressure-relief-2026/summary.md` orienta hipóteses a validar.
- Disco — `src/routes/review/+page.svelte`, `src/lib/review.ts`, `src-tauri/src/scan/{catalog,catalog_extended}.rs`, `src-tauri/src/batch/revalidate.rs` e `src-tauri/tests/ai_review.rs`. A exclusão do catálogo estendido está documentada também na observação OBS-05758f.

### Source Inventory

O pedido veio da conversa. Não há arquivos de origem em plans para inventariar.

| Source | Path | Type | Role | Fingerprint | Usage | Purpose |
|---|---|---|---|---|---|---|

### Source Promise Map

| PROM | Source | Locator | Approved intent | State |
|---|---|---|---|---|
| PROM-001 | Conversa de 12/12/2026 | “liberasse muito mais e sozinho” | Ampliar o alívio automático de memória e tornar o ganho verificável | required |
| PROM-002 | Conversa de 12/12/2026 | “chat na tela” e “harness selecionado” | Conversar no aplicativo com a configuração de IA escolhida | required |
| PROM-003 | Conversa de 12/12/2026 | “usar os comandos e interagir internamente” | Permitir que a IA consulte o Monitor e use os resultados na conversa | required |
| PROM-004 | Conversa de 12/12/2026 | “esses arquivos que selecionei” | Responder sobre a seleção concreta e ajudar a preservar arquivos importantes | required |
| PROM-005 | Conversa de 12/12/2026 | “ajudo na escolha” | Ajudar a identificar e selecionar o que é realmente dispensável | required |
| PROM-006 | Conversa de 12/12/2026 | “node_modules, vendor, logs, cache” | Distinguir o que pode ser recriado do que faria falta em cada exemplo | required |

## Open questions

1. [research-able] **Engenharia.** Quais arquivos antigos do C: em AppData e nas pastas de usuários e programas ficam fora do catálogo atual? Mapear sinais de origem, atividade e possibilidade de recuperação sem ampliar as regras de exclusão automática. O limite de autonomia foi resolvido na revisão.
2. [research-able] **Engenharia.** Nos episódios em que falta alívio, quais consumidores ficam fora das regras e quais aceitam devolver memória sem perder trabalho? Cruzar leituras, ações e recusas, depois validar em ambiente controlado.
3. [testable] **Produto e QA com o dono.** A política candidata reduz pressão sustentada sem interromper trabalho e a comparação de marcas evita erros em relação à lista atual? Usar casos equivalentes e registrar o ganho considerado útil.

## Additional files

- [Alternativas de interação e autonomia](solution-options.md)
- [Oportunidades e situações para testar](expansion-scout.md)
