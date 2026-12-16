---
feature: safe-resource-recovery
status: approved
identity: .aioson/context/identity.md
references: extracted
design_skill: interface-design
surface_mode: operate
approved_at: 2026-12-13T02:13:40.240Z
---

# Aioson OS Monitor · Conversa e alívio

## Visual direction

- register: technical
- thesis: A pessoa compara arquivos e resposta lado a lado, sem memorizar caminhos ou perder as marcas.
- anti-goals: velocímetros sem dados, promessas de aceleração, ouro fora da confirmação.
- composition signature: A régua do C: sobre cinco linhas projeta o ganho imediato da seleção sem contar a quarentena e, em Saúde, a pauta recebe a curva de RAM.

- composition family: navegação fixa de 232 px, coluna operacional de largura flexível e conversa de 360 px, com a régua alinhada às linhas da seleção.
- material family: tinta e zinco da identidade do projeto, divisórias de 1 px e superfícies sem sombra. Inter na interface, JetBrains Mono nos números, Georgia em itálico na decisão humana.
- motion family: feedback em 120 ms, projeção em 220 ms e movimento reduzido sem transições.

## Design system decision

reuse · identidade de escopo do projeto, já promovida pelo dono em 04/12/2026. Reutilizar os tokens de src/lib/styles/tokens.css. Nenhuma consolidação pendente.

## Refinement budget

default · uma rodada consumida, nenhuma restante.

## Screen inventory

| Tela | Interação e estado |
|---|---|
| Revisão | Filtrar, marcar, consultar a seleção, inspecionar evidências e alterar marcas. Itens ativos ou protegidos ficam indisponíveis neste ensaio |
| Perguntar ao Monitor | Resposta contextual, nova pergunta, origem da resposta, espera, cancelamento, cobertura parcial, falha e invalidação |
| Lote e histórico | Conferência, cancelamento, limpeza simulada, bloqueio por uso e restauração de quarentena |
| Saúde | Curva de memória, antes e depois, motivo da ação ou ausência de alvo e pausa da política adicional |
| Preferências | Escolha simulada de harness e reserva. A política conservadora é uma hipótese em revisão |

## Core interactions

- `review-selection` PROM-004
- `ask-monitor` PROM-002
- `inspect-evidence` PROM-003
- `compare-selection` PROM-005
- `apply-marks` PROM-005
- `review-batch` PROM-006
- `inspect-pressure` PROM-001
- `pause-policy` PROM-001

## Runtime matrix

- primary: #/revisao
- loading: #/revisao?state=loading
- empty: #/revisao?state=empty
- error: #/revisao?state=error
- success: #/revisao?state=success
- health: #/saude

## Quality evidence

- verdict: pass
- evidence: .aioson/context/features/safe-resource-recovery/visual-evidence.json
- craft: 2/4
- runtime: measured
- routes: 6

Simulação local (mock only — refresh resets, no backend). As leituras e respostas são exemplos roteirizados. Atualizar apaga alterações. A demonstração cobre as áreas afetadas do aplicativo, sem serviço real de IA, acesso a disco ou controle de processos. Não há autenticação. Conteúdo em pt-BR. A tradução para inglês e o comportamento da janela Tauri permanecem para validação no produto.

A conversa aparece na primeira tela em ambas as larguras. Em janela estreita ela fica acima da lista para manter a pergunta visível. O guia de três passos abre na entrada sem fragmento e retorna pelo botão de ajuda. A régua acompanha as marcas com transição de largura de 220 ms, desativada com movimento reduzido. A projeção exclui a quarentena. Precisão medida de 100/100 no modo operacional, com o acabamento discreto do tema do Monitor.

No teste independente de primeiro contato, a pessoa identificou o papel das quatro telas e escolheu comparar os 10,5 GB sugeridos com os 15,3 GB marcados. O termo harness foi esclarecido nas preferências. O roteiro walkthrough.json passou nos 79 passos do Chromium, incluindo a pergunta digitada, a invalidação da análise, o cancelamento, a recusa de um alvo em uso e a recuperação da quarentena. Evidência em browser/monitor-revisao-e-alivio.json.
