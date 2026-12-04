---
feature: c-drive-space-guard
status: approved
identity: .aioson/briefings/c-drive-space-guard/identity.md
references: extracted
surface_mode: operate
design_skill: interface-design (default)
approved_at: 2026-12-04T03:20:19.662Z
---

# Prototype manifest — c-drive-space-guard

> Mock only — refresh resets, no backend. O protótipo modela o contrato visual e de interação; não prova integração com disco, Docker, WSL ou CLIs de IA.

## Design system decision

- Choice: `references` para os tokens, `intent` para os padrões de componente. A F15 foi aceita como `identity-intent` na rodada 1 (`.aioson/briefings/c-drive-space-guard/refinement-feedback.applied-round1.json`), mas a nota do dono apontou o próprio design system como fonte. Os tokens saem dessas referências; os padrões provados pelo protótipo só entram no registro depois da aceitação visual.
- Authorizing words: nota do dono na F15: "Local do design system identity arquivos C:\dev\aioson-com\.aioson\explorations\aioson-ecosystem-identity\runs\variant-d\design-dna".
- Reference input: Design-DNA v1 "Tinta & Ouro", copiado sem alteração para `.aioson/briefings/c-drive-space-guard/references/identity/` (`DESIGN-DNA.md`, `tokens.css`, `tokens.json`). O `identity.md` da exploração de origem traz a paleta azul anterior e não foi usado.
- Product material: **Zinco** (novo, 8º material da família), escolhido pelo dono em 2026-12-03. Tinta `#9FBDB6`, porcelana `#3F6B63`. Uso: navegação ativa, foco, marca do scanner, progresso de varredura, projeção na régua.
- Identity record: `.aioson/briefings/c-drive-space-guard/identity.md` (`source: references`, `scope: briefing`, `theme: dark`, `register: technical`), verificado com `verify:artifact --kind=identity` sem issues. Inclui o Zinco, washes opacos e tintas `*-ink` para contraste no tema porcelana.
- Design seed: `.aioson/context/features/c-drive-space-guard/design-seed.json` registrado a partir da identidade (polo escuro aplicado). Os candidatos sorteados (duo-accent-148, mono-285, mono-115) não foram usados: a identidade do dono prevalece sobre o sorteio. Razão de produto para a família de cores compartilhada: o Clean Dev é mais um software do ecossistema do dono e herda o mesmo DNA de propósito.
- Scope: esta briefing (`scope: briefing`).
- Consolidation: pending. Os padrões de componente provados pelo protótipo (régua, fila de revisão, gate, folha de detalhe) entram no mesmo `identity.md` só depois que o dono aceitar a direção visual.

## Visual direction

- Register: **Technical** (ferramenta de dev; o dado é o ponto). Superfície `operate`: precisão e densidade, não ornamento.
- Thesis: um instrumento de medição do `C:`, não um "otimizador". Cada GB tem origem, regra, explicação e passa por um gate humano em ouro antes de sair.
- Anti-goals: (dono) nada de visual de "otimizador milagroso" de PC, sem velocímetro, nota de saúde 0 a 100, foguete ou "turbo"; (dono) nada de botão único "Limpar tudo" sem revisão; (DNA) nenhum azul estrutural e nenhum neon sobre preto; (DNA) ouro nunca é a cor do produto, só do gate de confirmação.
- Signature move: **a Régua do C:**. Uma faixa horizontal do drive inteiro desenhada sobre a Pauta do DNA (cinco linhas de 1px), com as marcas de aviso (15 GB, cobre) e crítico (5 GB, perigo). Ao marcar itens na revisão, um segmento em zinco projeta o espaço livre depois da limpeza.
- Composition signature: régua do drive em largura total no topo, lista densa agrupada por categoria logo abaixo, painel lateral de detalhe do item e o gate em ouro ancorado no rodapé da lista.
- Voices (DNA): estrutura em Inter; máquina em JetBrains Mono (caminhos, tamanhos, IDs de regra, tempos); intenção humana em Georgia itálico, curta, só no momento de decidir.
- composition family: régua + lista densa + gate ancorado
- material family: tinta quente com regras de 1px e Pauta; sem sombras fora do modal
- motion family: feedback de estado abaixo de 150 ms; o segmento projetado desliza ao selecionar; progresso de varredura em zinco; estático com `prefers-reduced-motion`

## Screen inventory

| Route | Screen | Purpose | States |
|---|---|---|---|
| `#/painel` | Painel | Home com widgets de decisão: régua, lista pronta, Docker, maiores fontes, quarentena, última limpeza | saudável, aviso, crítico |
| `#/revisao` | Revisão | Fila de candidatos com explicação da IA, seleção, ignorar, projeção e gate | varrendo, IA analisando, IA indisponível, vazio, populado |
| `#/execucao` | Execução do lote | Progresso por item com revalidação, quarentena copiar→conferir→apagar, cancelar | executando, concluído, parcial, recuperado após interrupção |
| `#/docker` | Docker | Prune → confirmar parada → compactar (UAC) → reiniciar; guia para mover o disco ao D: | etapas, elevação recusada, concluído |
| `#/quarentena` | Quarentena | Itens incertos movidos ao D:, restaurar, apagar agora, expiração | populado, vazio, D: indisponível |
| `#/historico` | Histórico | Lotes anteriores e detalhe por item | populado, vazio |
| `#/config` | Configurações | Limites, leitura, provedor de IA, escopo, protegidos, quarentena, projeto ativo, autostart, tema | válido, inválido |
| `#/bandeja` | Bandeja e notificação | Popover da bandeja do Windows e notificação de crítico, em taskbar clara e escura | aviso, crítico |

## Core interactions

- `scan-now`: "Analisar agora" roda a varredura, mostra a lista por regras e depois as anotações da IA (PROM-002, PROM-009)
- `select-candidate`: marcar ou desmarcar um item atualiza a projeção na Régua do C: e os totais do gate
- `select-recommended`: marca só o regenerável de projetos parados
- `open-item-detail`: explicação da IA, custo de regenerar, destino e projeto (PROM-009)
- `filter-category`: Tudo, Regenerável, Incerto, Protegido
- `search-path`: busca por caminho ou regra
- `filter-source-from-home`: clicar numa fonte do painel abre a revisão filtrada
- `ignore-once`: ignorar nesta varredura, com desfazer
- `ignore-always`: vira caminho protegido, com desfazer
- `confirm-batch`: gate em ouro abre o modal com apagar de vez e quarentena separados (PROM-010)
- `cancel-confirm`: Cancelar ou Esc fecha sem agir
- `run-batch`: revalida cada item; quarentena faz copiar, verificar, apagar origem (PROM-008)
- `cancel-batch`: para depois do item atual; restantes ficam como não processados
- `batch-recovered`: aviso de lote interrompido e retomado
- `docker-prune`: limpa imagens, cache de build e containers parados; volumes desmarcados (PROM-005)
- `docker-stop-confirm`: modal lista os containers antes de parar
- `docker-compact-uac`: pedido de elevação; Não mostra o erro e as saídas
- `docker-restart`: reinicia ou deixa parado
- `docker-move-guide`: passos para mover o disco do Docker para o D:
- `quarantine-restore`: modal e volta ao caminho original
- `quarantine-purge`: modal destrutivo e apaga do D:
- `history-expand`: detalhe por item do lote
- `settings-validate`: máscara, validação no blur e no salvar, erro inline
- `settings-save`: salva e confirma
- `provider-select`: Claude Code, Codex ou sem IA, com a chamada exibida
- `protect-path-add`: adiciona caminho protegido com validação
- `protect-path-remove`: modal de confirmação
- `scan-root-add`: adiciona raiz extra com validação
- `tray-popover`: ícone da bandeja abre o resumo, em taskbar escura e clara
- `windows-toast`: notificação de crítico com Revisar e Depois
- `theme-toggle`: tinta ou porcelana
- `tour`: tour de primeira abertura e botão de ajuda para reabrir

## Runtime matrix

- entry: #/painel
- primary: #/revisao
- loading: #/revisao?state=scanning
- empty: #/revisao?state=empty
- error: #/revisao?state=ai-off
- success: #/execucao?state=done
- partial-batch: #/execucao?state=partial | state=error
- recovered-batch: #/execucao?state=recovered | state=success
- docker: #/docker
- docker-uac-refused: #/docker?state=uac-refused | state=error
- quarantine: #/quarentena
- quarantine-d-unavailable: #/quarentena?state=d-unavailable | state=error
- quarantine-empty: #/quarentena?state=empty | state=empty
- history: #/historico
- settings-invalid: #/config?state=invalid | state=error
- tray-critical: #/bandeja?state=critico

Não aplicável: permissão negada (app pessoal, usuário único, sem contas).

## Refinement budget

- Choice: default (o dono não pediu para parar nem limitou o escopo).
- Budget: 1 ciclo limitado (inspecionar, reparar, verificação final).
- Status: consumido em 2026-12-03. Outro ciclo só com pedido explícito do dono.
- O que o ciclo corrigiu: contraste (washes opacos e tintas `*-ink`), profundidade só em bordas, rótulos acima de títulos, layout no celular (navegação em ícones, alvos de 44 px, tabelas empilhadas, gate compacto), quebra de caminhos nas barras, estados expostos no contêiner, projeção da régua animada, entrada entre telas e 14 achados do teste de primeiro contato (texto do histórico e da expiração da quarentena, números do Docker, contagem de candidatos, mock da bandeja, notas internas removidas da UI).

## Quality evidence

- verdict: pass
- evidence: .aioson/context/features/c-drive-space-guard/visual-evidence.json
- craft: 2/4 (operate; precisão 93/100 contra a barra de 60)
- runtime: measured (Playwright Chromium, desktop e celular de 360 px)
- routes: 16

Checagens feitas de fato:
- `verify:artifact --kind=visual --runtime --screenshots`: 0 issues, 32 capturas (16 rotas da matriz em desktop e celular), estados loading, empty, error e success visíveis, contraste mínimo de 4,5:1 atendido, profundidade só em bordas, 0 tiques de geração, 0 travessões em prosa.
- Inspeção visual própria das capturas `primary-desktop`, `primary-mobile` e `entry-desktop`, mais o tema porcelana (revisão e bandeja) capturado à parte com Playwright.
- Tour de primeira abertura: 5 passos (`data-aioson-tour`), reabre pelo botão de ajuda; provado no roteiro.
- `data-aioson-primary`: a lista da revisão começa dentro da primeira dobra em desktop e celular.
- Microinterações da assinatura: o segmento de projeção da Régua do C: desliza de largura ao marcar ou desmarcar (220 ms, desligado com `prefers-reduced-motion`); progresso da varredura em zinco.
- Roteiro de navegação: `aioson browser:run` com `.aioson/briefings/c-drive-space-guard/walkthrough-prototype.json`, 73/73 passos, PROM-001 a PROM-012 todas `pass`. Relatório em `.aioson/briefings/c-drive-space-guard/browser/c-drive-space-guard-prototype.json`.
- Teste de primeiro contato: um agente sem acesso ao briefing descreveu o produto como "app de bandeja para devs que vigia o espaço do C:, acha lixo de desenvolvimento e só libera espaço depois de confirmação", coerente com as promessas. Os 14 achados dele foram corrigidos no ciclo.

Avisos restantes, com razão registrada:
- Motion ambition: superfície `operate` no registro Technical. O movimento é feedback de estado (até 220 ms), a projeção da régua, o progresso da varredura e uma entrada curta entre telas. Sem loop ambiente nem reveal por rolagem, de propósito.
- Repetição de paleta entre projetos: o Clean Dev herda de propósito o Design-DNA "Tinta & Ouro" do ecossistema do dono (`identity.md`, `source: references`); o material próprio é o Zinco.
- Celular, filtro segmentado: rola na horizontal dentro do próprio controle, de propósito.
- Celular, bandeja: o mock reproduz os tamanhos reais da taskbar e da notificação do Windows (botões de 30 a 32 px).
- Celular, interruptores de 48×28 px: área de toque menor que 44 px de altura; o app real é desktop.

Limitações:
- Mock only: atualizar a página zera tudo; sem disco, Docker, WSL, CLIs de IA ou Windows reais.
- Tempos de varredura, de resposta da IA e de compactação são simulados.
- O procedimento real de compactação do `.vhdx` e a mudança de local do disco do Docker continuam como pesquisa (pergunta 7 do briefing).
