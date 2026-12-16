# Expansion Audit - safe-resource-recovery

## Inputs

- Modo prior-artifact. Apoio à decisão sem força normativa. Os requisitos ficam em `.aioson/context/prd-safe-resource-recovery.md`.
- Briefing, seis decisões do review, `expansion-scout.md`, `prototype.html` e manifesto em `.aioson/briefings/safe-resource-recovery/`. Expansão de Produto em `.aioson/context/features/safe-resource-recovery/scope-expansion.md`.
- Duas passagens sobre cobertura e comportamento em uso. Evidências em `src-tauri/src/pressure/control.rs`, `src-tauri/src/ai/payload.rs`, `src/lib/review.ts`, `src-tauri/src/settings/validate.rs`, `src-tauri/src/quarantine/transfer.rs` e nos testes de pressão e configuração.
- Os 30 testes selecionados do núcleo e 86 da interface exercitam a versão atual. A devolução adicional de RAM ainda precisa ser demonstrada no Windows.

## Opportunities

| Opportunity | Actor / friction / evidence | Mechanism and before → after | Value / confidence | Cost / downside | Bucket | Disposition / owner | Validation |
|---|---|---|---|---|---|---|---|
| Conservar a decisão mais recente | Quem revisa arquivos pode trocar marcas enquanto aguarda a resposta. A revisão automática também altera a lista | Uma comparação antiga pode parecer atual → invalidar após mudanças, mesmo que desfeitas, e reconferir no aceite | Alto / alta | Pode exigir outra consulta | Proteção | Incorporada ao PRD por Sheldon | AC-SR-32 e 33 com retorno tardio e alteração seguida de reversão |
| Medir alívio sem confundir ação e efeito | Quem retorna à máquina vê o freio, mas precisa saber se ganhou RAM | Ação registrada → comparar carga equivalente e medir efeito sustentado, inclusive quando piora | Alto / hipótese de eficácia pendente | Requer ensaio no Windows | Evidência | Critério incorporado por Sheldon, prova a cargo de Dev e QA | AC-SR-02 e 06 com trabalho vivo |
| Explicar o espaço transferido | A régua e o lote tratam a quarentena de formas distintas | Total marcado → projeção direta separada da transferência e da leitura final | Alto / alta | A projeção conservadora pode ficar abaixo do ganho observado | Clareza | Incorporada por Sheldon | AC-SR-26 e 29 com o exemplo do protótipo |

## Findings

| Severity | Finding | Approved promise / evidence | Required correction |
|---|---|---|---|
| Alta | O exemplo previa quarentena no C:, incompatível com o destino aceito | PROM-004 e PROM-005, `src-tauri/tests/settings_store.rs` | Separar destino, projeção e medição. Preservar recuperação em falhas |
| Alta | A igualdade final da seleção não prova que a sugestão continua válida | PROM-003 e PROM-005, fluxo de comparação no protótipo | Expirar consultas e comparações substituídas. Simular sem alterar proposta |
| Média | A transição de atenção ao crítico podia repetir intervenções | PROM-001, `src-tauri/src/pressure/control.rs` | Especificar janela, desfazer, prioridade da emergência e reinício |

## Operational Surface Audit

| Object / in-scope action | Surface / state gap | Promise affected | Correction or exclusion rationale |
|---|---|---|---|
| Política e episódio | Usuário em Saúde pausa, retoma e consulta a medição | PROM-001 | Preservar preferência após falha, identificar lacunas e impedir repetição até normalização |
| Pergunta temporária | Usuário cancela ou troca de contexto. O provedor reserva recebe a consulta mínima | PROM-002 e PROM-003 | Descartar resposta vencida e manter limites também na continuação |
| Seleção e parecer | Usuário compara, aceita em parte ou desfaz na revisão | PROM-004 a PROM-006 | Revalidar marcas elegíveis. Manter as proteções locais e explicar vendor sem incluí-lo |
| Lote e cópia | Usuário confirma o lote, verifica Histórico e restaura pela Quarentena | PROM-004 e PROM-006 | Conferir a cópia antes de remover da origem. Preservar cópia recuperável em conflito ou interrupção |

## PRD Changes and Deferred Options

- Incorporados os critérios AC-SR-31 a 34 e os ramos BR-SR-13 a 20. Mantidas as oito capacidades e as interações aprovadas.
- Histórico persistente de conversa e simulador de políticas ficam fora desta entrega. Produto poderá avaliar demanda e custo de retenção em outra iniciativa.
- Excluída a ampliação dos poderes do chat ou da limpeza automática. O usuário mantém o controle sobre a seleção e a execução.

## Sheldon Decision

Prosseguir para planejamento após as correções no PRD. A prova do ganho sustentado é condição para aceitar a implementação de CAP-relief. O protótipo e as decisões aprovadas permanecem intactos.
