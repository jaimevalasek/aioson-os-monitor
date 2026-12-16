---
feature: ai-model-selection
status: approved
identity: .aioson/context/identity.md
references: extracted
design_skill: interface-design
surface_mode: operate
approved_at: 2026-12-12T06:34:54.764Z
---

# Escolha de modelo e esforço

mock only — refresh resets, no backend

## Visual direction

- Register: technical
- Tese: o formulário segue a linguagem de Configurações. A ordem de tentativa fica à vista ao comparar esforço e provedor.
- Assinatura de composição: as escolhas à esquerda alimentam uma linha vertical de tentativas à direita, que termina nas regras locais do Monitor.
- Antiobjetivos: medidores de inteligência, preços inventados, brilhos e botões dourados de confirmação de limpeza.
- composition family: formulário e sequência de tentativas
- material family: tinta quente, superfícies com bordas e seleção em zinco
- motion family: transição curta de escolhas e foco, estática quando há redução de movimento

## Design system decision

reuse · identidade compartilhada do projeto em .aioson/context/identity.md, já extraída das referências. Não há nova identidade a consolidar.

## Refinement budget

default · uma rodada consumida, nenhuma restante. Ajustes de leitura, foco e sinalização da reserva.

## Screen inventory

| Screen | Route | Core | States |
|---|---|---|---|
| Revisão por IA | #/settings | Principal, modelo, esforço e catálogo | inicial, carregando, vazio, erro, modelo ausente, sem níveis |
| Ordem das tentativas | #/settings | Reserva, prazo, prévia, salvar e restaurar | reserva desligada, reserva explícita, sem IA, salvo |

## Core interactions

- `choose-provider` Trocar o provedor principal ou desligar a IA.
- `choose-model` Selecionar modelo ou voltar ao padrão do monitor.
- `choose-effort` Escolher apenas níveis compatíveis.
- `refresh-models` Atualizar a lista sem perder as seleções.
- `configure-fallback` Habilitar e configurar o outro provedor.
- `preview-attempts` Conferir a sequência e os parâmetros antes de salvar.
- `save-settings` Validar o prazo e guardar o rascunho.
- `reset-defaults` Voltar aos padrões antes de salvar.

## Runtime matrix

- entry: #/settings
- primary: #/settings?state=ready
- loading: #/settings?state=loading
- empty: #/settings?state=empty
- error: #/settings?state=error
- success: #/settings?state=success

A CLI sem acesso é representada por falha de consulta. Não há gestão de contas no Monitor. Os cenários, o tour, a simulação e a alternância de tema são recursos para inspecionar a prévia. A tela recorta a seção de IA. As opções são exemplos locais. A prévia exibe só os argumentos relativos ao modelo e esforço. A gravação vale até recarregar.

## Quality evidence

- verdict: pass
- evidence: .aioson/context/features/ai-model-selection/visual-evidence.json
- craft: 2/4
- runtime: measured
- routes: 6

A escolha de modelo apareceu no primeiro quadro em ambas as larguras. O guia abre no primeiro acesso e reabre pelo botão de ajuda. O roteiro em browser/walkthrough.json cobre a troca de modelo, nível, provedor, reserva, atualização e falhas, e a validação de 30 a 600 segundos. A tipografia e os controles seguem a tela operacional do aplicativo, com bordas de baixo contraste e transições curtas. As áreas de toque do prazo, da reserva e dos provedores têm pelo menos 44 px em tela estreita.

A identidade do Monitor define a paleta de tinta e zinco, compartilhada com as telas atuais por continuidade de marca. A linha de tentativas responde à seleção. A preferência por movimento reduzido elimina as transições. A primeira leitura independente percorreu as três etapas do guia e identificou a finalidade da tela. Quando apenas o principal tinha modelo explícito, o texto junto à reserva contradizia a sequência. O aviso local agora esclarece que a reserva precisa de um modelo nessa situação. A amostra demonstra só a proposta em revisão.
