---
slug: resource-pressure-guard
created_at: 2026-12-04
recommended: option-a
---

# Solution options: Guardião de memória e CPU com modo ausente

> Exploratório. Nenhuma opção está aprovada aqui; o @product escolhe. As decisões R-01 a R-04 do dono (ver `briefings.md`) já restringem o espaço: a IA não age sozinha, o trabalho ativo de agente nunca é encerrado automaticamente e no modo presente só o freio sem perda é automático.

## Option A: Reflexos por regras + IA conselheira + modo ausente (recomendada)

- Shape: o núcleo Rust mede memória e CPU a cada poucos segundos, monta as árvores de processos do Play e aplica a escada de alívio (frear → pausar → encerrar órfãos) conforme o modo (presente ou ausente). A IA (Claude Code/Codex) recebe um retrato quando o crítico persiste e devolve ações de uma lista fechada. O app valida e executa. O modo ausente amplia a autoridade dentro de R-01/R-02 e gera um relatório ao voltar.
- Operational surface: painel "Saúde" (gráfico curto, árvores de trabalho, ações manuais), bandeja com estado combinado (disco + pressão), notificações por episódio com "Desfazer", configurações (limiares, lista "nunca tocar", provedor de IA), alternância do modo ausente e relatório da ausência.
- Capability candidates and conditional lenses: medição e estados; atribuição ao Play; escada de alívio; notificação e desfazer; modo ausente (processos + disco); IA conselheira; log de ações. Lentes: controle e confiança (desfazer, auditoria, limites de autoridade), automação (gatilhos por limiar), observabilidade (log, relatório).

| Object | Parent / owner | Required actions | Management surface | Empty / error states |
|---|---|---|---|---|
| Árvore de trabalho do Play | Play (observada) | listar, ver detalhe, frear/soltar, pausar/retomar, encerrar (com confirmação), marcar "nunca tocar" | Painel "Saúde" | Play fechado ("nenhum processo do Play"); acesso negado |
| Ação de alívio | Episódio de pressão | ver, desfazer (se reversível) | Notificação + log | ação falhou (acesso negado, processo já saiu) |
| Episódio de pressão | Monitor | ver linha do tempo | Log / relatório | sem episódios ("tudo tranquilo") |
| Sessão do modo ausente | Dono | ligar (duração), desligar, ver relatório | Bandeja + painel | relatório vazio ("nada aconteceu") |
| Lista "nunca tocar" | Dono | adicionar, remover, ver padrões embutidos | Configurações | só padrões embutidos |
| Recomendação da IA | Episódio | ver, ver motivo de descarte | Log | IA indisponível → só regras |

- Value / Risk / Effort / Completeness: valor alto (cobre presente e ausente e mantém o trabalho vivo); risco médio (pausa x timeouts do harness, atribuição de órfãos); esforço médio (APIs Win32 de processo, novo módulo, 2 a 3 telas); completude alta para as promessas PROM-001 a PROM-012.

## Option B: Governador preventivo por job object

- Shape: assim que surge, cada filho direto do Play entra num job object do Clean Dev com teto de CPU (por exemplo 75% via `JOB_OBJECT_CPU_RATE_CONTROL`) e, opcionalmente, teto de commit. A pressão nunca chega a 90% porque os processos do Play não podem passar do teto.
- Operational surface: configurações de tetos, indicador "governador ativo", lista de árvores governadas.
- Capability candidates and conditional lenses: limites por job, notificação de estouro (flag NOTIFY), exceções por projeto.

| Object | Parent / owner | Required actions | Management surface | Empty / error states |
|---|---|---|---|---|
| Job governado | Clean Dev | criar ao detectar filho do Play, ajustar teto, liberar | Configurações / painel | falha ao aninhar (ordem de atribuição, UI limits) |

- Value / Risk / Effort / Completeness: valor alto para CPU (previne em vez de reagir); risco alto para memória, porque um teto de commit faz alocações falharem e os builds quebram com "out of memory", o oposto de "não parar as implementações"; a atribuição pode falhar quando o processo nasce e cria filhos antes de entrar no job. Esforço médio. Completude parcial: não tem modo ausente para disco nem IA. **Melhor como complemento (teto de CPU) do que como solução principal.**

## Option C: Fila de trabalhos pesados (semáforo por suspensão)

- Shape: o app reconhece trabalhos pesados (`cargo build`, `cargo test`, `playwright test`, `vitest`) e permite N simultâneos. Os excedentes ficam suspensos até um terminar, o que ataca a causa: vários agentes compilando ao mesmo tempo.
- Operational surface: fila visível (rodando / esperando), limite N configurável, "furar a fila" manual.

| Object | Parent / owner | Required actions | Management surface | Empty / error states |
|---|---|---|---|---|
| Trabalho pesado | Árvore do Play | classificar, enfileirar, liberar, furar a fila | Painel de fila | fila vazia; trabalho suspenso além do timeout do harness |

- Value / Risk / Effort / Completeness: valor potencialmente o maior (elimina picos simultâneos); risco alto, porque um trabalho suspenso por minutos parece travado para o agente, o timeout de comando estoura e o agente pode abortar ou repetir (a pergunta 4 testa isso); esforço alto (classificação confiável de "pesado"). Completude parcial. **Depende do resultado da pergunta 4.**

## Option D: Observar, avisar e gravar (sem agir)

- Shape: só monitoramento, notificações e gravador de voo (amostras dos últimos minutos salvas para análise depois de um travamento). Nenhuma ação automática.
- Operational surface: painel "Saúde", notificações, relatório de episódios.
- Value / Risk / Effort / Completeness: risco e esforço baixos, mas **não cumpre PROM-006 a PROM-008** (agir sozinho na ausência). Serve de primeira fatia ou de fallback com o modo automático desligado.

## Option E: IA como agente com shell (considerada e descartada por R-03)

- Shape: Claude Code/Codex recebem ferramentas (`taskkill`, PowerShell) e decidem e agem livremente.
- Motivo do descarte: o dono escolheu "regras agem, IA aconselha". Além disso, a IA falha justamente no pior momento (memória ≥ 95%, cada `claude.exe` com 0,3 a 0,7 GB), age de forma imprevisível e pode matar trabalho ativo.

## Comparison

| Option | Value | Risk | Effort | Completeness | Recommended |
|---|---|---|---|---|---|
| A: Reflexos + IA conselheira + modo ausente | Alto | Médio | Médio | Alta | **Sim** |
| B: Governador por job object | Alto (CPU) / negativo (memória) | Alto | Médio | Parcial | Como complemento (teto de CPU) |
| C: Fila de trabalhos pesados | Muito alto, se a pausa não quebrar agentes | Alto | Alto | Parcial | Só após a pergunta 4 |
| D: Observar e avisar | Baixo a médio | Baixo | Baixo | Não cumpre o modo ausente | Como primeira fatia |
| E: IA com shell | Médio | Muito alto | Médio | Alta | Não (R-03) |

## Recommendation

Opção A como base. O gravador de voo da D entra como apoio de diagnóstico. O teto de CPU da B pode virar um freio extra opcional. A C só volta se o teste da pergunta 4 mostrar que suspender trabalhos sob um agente não quebra o harness. O @product decide se o MVP entrega A inteira ou começa por D + degrau 1 (freio sem perda) e o modo ausente vem na sequência.
