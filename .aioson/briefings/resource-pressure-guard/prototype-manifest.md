---
feature: resource-pressure-guard
status: approved
identity: .aioson/context/identity.md
references: extracted
surface_mode: operate
design_skill: interface-design (default)
approved_at: 2026-12-04T16:45:26.125Z
---

# Prototype manifest: resource-pressure-guard

> Mock only. Recarregar a página volta ao estado inicial, e não há backend: os processos, as métricas, a IA e as notificações são simulados no navegador. O protótipo é referência de layout, estados e interações, não prova de integração.

## Design system decision

- Escolha: `reuse` da identidade do app com escopo de projeto.
- Palavras do dono: finding F13 aceito na rodada 1 de refinamento ("Reusar a identidade do app com escopo de projeto").
- Registro usado: `.aioson/context/identity.md` (scope: brand). Ele foi promovido nesta sessão a partir do registro da `c-drive-space-guard`, com o mesmo conteúdo, e bate com o sistema implementado em `src/lib/styles/tokens.css` e `src/lib/styles/app.css`.
- Consolidação: nenhuma nova. O protótipo reaproveita tokens e classes reais do app (copiados de `src/lib/styles/`), sem segundo sistema visual. O protótipo e o manifesto da `c-drive-space-guard` não foram reaproveitados.

## Visual direction

- Register: Technical (o dado é o ponto). Superfície de operação: o dono vem decidir e operar.
- Thesis: a pressão da máquina lida como uma pauta. Memória e CPU correm sobre as mesmas linhas da Régua do C:, com os limiares de 80, 90 e 95% marcados. Ao lado, a escada mostra o que o app já fez sozinho, com o motivo e o desfazer de cada passo.
- Anti-goals:
  - nada de "otimizador milagroso": sem velocímetro, sem nota de saúde de 0 a 100, sem botão "turbo" ou "liberar RAM";
  - nada de monitor genérico com medidores circulares e gráficos coloridos de tudo;
  - nenhuma ação automática escondida: toda ação aparece com o alvo, o motivo e, quando dá, o desfazer.
- Signature move: **Escada de alívio**. Os quatro degraus (freio, pausa, órfãos, emergência) ficam empilhados como uma régua vertical. O degrau ativo acende em zinco, a emergência fica armada em perigo com o limiar visível, e cada degrau mostra a ação já tomada no episódio.
- Composition signature: régua de pressão em largura total no topo (memória e CPU sobre a pauta, gravador de voo de 10 minutos), escada de alívio à esquerda, árvores do Play numa tabela densa à direita, e o modo ausente como faixa com o único botão de ouro (o gate de autorização).
- composition family: shell de operação com régua de largura total + grade 12 colunas (5/7) + tabela densa
- material family: borders-only sobre tinta quente, pauta de 1 px a cada 8 px
- motion family: feedback de estado de 120 ms; contagem regressiva da emergência em largura; nada decorativo

## Screen inventory

| Rota | Tela | Estados demonstráveis |
|---|---|---|
| `#/painel` | Painel do C: com a faixa compacta de pressão (decisão F12) | normal, crítico |
| `#/saude` | Saúde: régua de pressão, escada de alívio, árvores do Play, fora do Play, modo ausente | normal, crítico, emergência, ausente, carregando, erro de leitura, sem processos do Play |
| `#/saude/relatorio` | Relatório da ausência e gravador de voo | com ações, vazio |
| `#/configuracoes` | Configurações de pressão: limiares, freio preventivo, limpeza automática, IA, pausa, lista "nunca tocar" | populado, erro de validação |
| `#/bandeja` | Popover da bandeja com disco e pressão combinados | normal, crítico, ausente |

## Core interactions

Cada linha é uma interação clicável no protótipo, com as promessas que demonstra.

- `freio-desfazer`: no degrau 1, na notificação do Windows ou na árvore, "Desfazer" ou "Soltar freio" devolve a prioridade normal (PROM-012)
- `freio-manual`: "Frear" numa árvore aplica prioridade abaixo do normal e Efficiency mode (PROM-003, PROM-012)
- `pausa-confirmar`: no degrau 2, "Pausar playwright test…" abre um modal com a consequência; "Pausar" congela o trabalho mais novo, mostra a contagem até a retomada e oferece "Retomar agora" (PROM-002, PROM-008)
- `orfaos-encerrar`: no degrau 3, "Encerrar os 2…" lista os processos sem dono vivo no modal e os encerra, devolvendo a memória (PROM-002, PROM-008)
- `emergencia-contagem`: no cenário emergência, a notificação conta 15 s com "Cancelar" e "Encerrar agora"; sem resposta, encerra o culpado e mostra o aviso enviado à sessão de origem (PROM-013, PROM-018)
- `emergencia-cancelar`: "Cancelar" desarma a emergência e registra quem cancelou (PROM-018)
- `arvore-detalhe`: clicar numa árvore mostra o comando com segredos ocultos, a pasta, os processos, a sessão de origem e as ações permitidas (PROM-002, PROM-004)
- `protegido-bloqueado`: Play, bancos e CLIs de agente mostram "Encerrar" desabilitado com o motivo (decisão F5)
- `nunca-tocar`: "Nunca tocar" numa árvore e a lista nas configurações, com adicionar, remover e validação (decisão F5)
- `ausente-ligar`: "Estou saindo…" (o gate em ouro) abre o modal com a duração e o que o app pode e não pode fazer; "Ligar modo ausente" mostra a faixa e muda a escada (PROM-006, PROM-007, PROM-008, PROM-017)
- `ausente-volta`: "Simular sua volta" abre o resumo da ausência e pergunta se desliga (decisão F1)
- `ausente-desligar`: "Desligar" na faixa, no painel ou na bandeja (decisão F1)
- `relatorio-ausencia`: a linha do tempo das ações, as pendências, o aviso à sessão e o gravador de voo antes da última parada (PROM-005, PROM-010, decisão F8)
- `config-validar`: limiares com máscara numérica e validação ao sair do campo e ao salvar (atenção < crítico < emergência); "Restaurar padrões" (PROM-001, PROM-014, PROM-015)
- `config-switches`: freio preventivo e limpeza automática do regenerável liga/desliga (decisão F6, PROM-017)
- `painel-faixa`: a faixa de pressão no Painel leva à aba Saúde (decisão F12)
- `bandeja-popover`: o popover da bandeja combina C:, memória e CPU e liga ou desliga o modo ausente (PROM-005)
- `cenario-simulado`: o seletor "simulação" troca entre normal, crítico, emergência e ausente
- `tour`: o tour de primeira abertura tem 5 passos e reabre pelo botão "?"

## Runtime matrix

- entry: #/saude?state=critico
- primary: #/saude?state=critico
- normal: #/saude?state=normal
- emergency: #/saude?state=emergencia
- away: #/saude?state=ausente
- loading: #/saude?state=loading
- error: #/saude?state=error
- empty: #/saude?state=semplay
- success: #/saude?state=resolvido
- report: #/saude/relatorio
- report-empty: #/saude/relatorio?state=empty | state=empty
- home-strip: #/painel
- settings: #/configuracoes
- settings-invalid: #/configuracoes?state=error | state=error
- tray: #/bandeja

## Refinement budget

- Escolha: `default` (um ciclo de refinamento limitado, sem pergunta prévia).
- Orçamento: 1 ciclo; consumido: 1 (inspeção → reparo → verificação final). Outro ciclo só com pedido explícito.

## Quality evidence

- verdict: pass
- evidence: .aioson/context/features/resource-pressure-guard/visual-evidence.json
- craft: 2/4 (operate; precisão 100/100 contra a barra de 60)
- runtime: measured (Playwright Chromium, desktop de 1280 px e celular)
- routes: 15

Checagens feitas de fato:
- `verify:artifact --kind=visual --runtime --screenshots`: 0 issues, 30 capturas (15 rotas da matriz em desktop e celular), 0 falhas de contraste, nenhuma rolagem horizontal, estados loading, empty, error e success visíveis, `tells 0`, `em_dash_prose 0`.
- Roteiro `walkthrough-prototype.json` via `aioson browser:run --prototype`: 91/91 passos, com PROM-001 a PROM-015, PROM-017 e PROM-018 provadas. A PROM-016 (superaquecimento) está `deferred` no briefing e não é demonstrada. Relatório em `.aioson/briefings/resource-pressure-guard/browser/resource-pressure-guard-prototype.json`.
- Smoke próprio com Playwright em 14 rotas, em 1440×900 e 390×844: nenhum erro de console, nenhum estouro; pausa, órfãos, proteção, modo ausente, emergência, validação de configurações e tour exercitados.
- Tour de primeira abertura: 5 passos (`data-aioson-tour`), reabre pelo botão "?", provado no roteiro.
- `data-aioson-primary` (escada de alívio): começa dentro da primeira dobra no desktop (y ≈ 430 de 900) e no celular (y ≈ 570 de 844).
- Microinteração do signature move: o degrau ativo da escada muda de estado com transição de 120 ms; a emergência mostra uma contagem regressiva em largura (15 s), estática com `prefers-reduced-motion`.
- Primeiro contato com olhos novos: um subagente que nunca viu o produto descreveu cada tela de acordo com as promessas do briefing (régua de pressão, escada, processos do Play, modo ausente, relatório e emergência com 15 s para cancelar) e separou corretamente o que o app faz sozinho do que pede ao dono. Veredito: sem divergência de completude. As incoerências que ele apontou foram corrigidas neste ciclo: freio desfeito sob pressão, CPU depois da emergência, horários do modo ausente, totais do relatório, guia da sugestão da IA, seletor de simulação fora da Saúde e controle da IA nas configurações.

Avisos mantidos, com motivo:
- `cross-project palette repetition` (acento ~21° sobre fundo escuro): é a identidade do app ("Tinta & Ouro + Zinco", `src/lib/styles/tokens.css`), reusada com escopo de projeto por decisão do dono (F13). Mudar a paleta quebraria a continuidade com as telas já implementadas.
- `button.switch 48x28` no celular: é o componente de switch que já existe no app (`src/lib/styles/app.css`). Fica registrado para o @dev ampliar a área de toque desse componente no app inteiro, não só aqui.
- `motion ambition unanswered`: recusada de propósito. A identidade do app (`.aioson/context/identity.md`, seção Motion) e o registro Technical limitam o movimento a feedback de estado (120 a 220 ms) e às entradas curtas de toasts e telas já existentes no app. O único movimento autoral é a contagem regressiva da emergência, que explica um estado. Um sistema de entrada ou reveal por rolagem numa ferramenta de monitoramento seria decoração.
- `craft 2/4 (operate)`: superfície de operação. Os níveis de material e de movimento ambiente ficam de propósito fora do registro Technical (borders-only, movimento só como feedback de estado); a precisão de 100/100 é a barra que vale para operação.
- Texto voltado ao dono, mantido de propósito: as referências PROM nos cartões do tour e a nota "entrega a definir (pergunta 15 do briefing)" no aviso à sessão. Elas ligam o protótipo às promessas e mostram uma decisão ainda aberta.

Limitações:
- Mock local: métricas, processos, IA, notificações do Windows e o aviso à sessão são simulados; recarregar volta ao estado inicial. Nada aqui prova integração com o Windows, o Play ou as CLIs.
- O mecanismo real de aviso à sessão de origem continua em aberto (pergunta 15 do briefing).
- Revisão, Docker, Quarentena e Histórico são telas da `c-drive-space-guard` e aparecem só como "fora deste protótipo".
