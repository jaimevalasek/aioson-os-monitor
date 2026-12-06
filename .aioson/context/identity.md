---
kind: identity
scope: brand
slug: project
source: references
generated_by: reference-identity-extract
generated_at: 2026-12-04
confidence: high
theme: dark
register: technical
base_unit: 4px
---

## Design pillars

1. **Tinta quente, nunca azul.** O chão é tinta quente (`#0B0A08`) e a luz é porcelana (`#F1EDE3`). Cinzas são quentes. O único frio da família é acento, nunca fundo.
2. **Um metal por software, ouro só no gate.** Cada software tem o seu material. O ouro é a batuta da família e aparece apenas quando uma pessoa decide. No Aioson OS Monitor, o gate é a confirmação do lote de limpeza.
3. **Três vozes com papéis fixos.** Estrutura em sans, máquina em mono (caminhos, tamanhos, IDs, tempos), intenção humana em serif itálico curto. A máquina nunca fala em serif; a intenção nunca fala em mono.

## Palette

Tema padrão: **tinta** (escuro). Tema alternativo: **porcelana** (claro), com os mesmos slots.

| Papel | Token | Tinta | Porcelana |
|---|---|---|---|
| Fundo | `tinta` | `#0B0A08` | `#F1EDE3` |
| Fundo alternado | `tinta-2` | `#0F0D0A` | `#E9E4D6` |
| Superfície | `superficie` | `#161310` | `#F9F6EE` |
| Superfície elevada | `superficie-2` | `#1D1914` | `#FFFDF7` |
| Sólido (modal, menu) | `solido` | `#242019` | `#FFFDF7` |
| Texto principal | `marfim` | `#F5F1E8` | `#1C1710` |
| Texto secundário | `marfim-2` | `#CDC5B4` | `#4C4436` |
| Metadados | `fumaca` | `#8F8674` | `#6F6555` |
| Borda | `linha` | `rgba(224, 203, 163, .14)` | `rgba(92, 74, 44, .14)` |
| Borda forte | `linha-2` | `rgba(233, 214, 177, .28)` | `rgba(92, 74, 44, .28)` |
| Gate (decisão humana) | `ouro` | `#E8BA52` | `#8A6512` |
| Material do produto | `zinco` | `#9FBDB6` | `#3F6B63` |
| Saudável / sucesso | `patina` | `#6EC6A2` | `#177A58` |
| Aviso | `cobre` | `#D8895B` | `#A55A30` |
| Crítico / erro | `perigo` | `#E25D5D` | `#BF3D47` |

Tons opacos de fundo (washes), misturados sobre `superficie`, para chips, faixas e a linha selecionada:

| Token | Tinta | Porcelana |
|---|---|---|
| `zinco-wash` | `#282926` | `#E6E8E0` |
| `zinco-wash-2` | `#3A3F3B` | `#D0D7CF` |
| `cobre-wash` | `#2D2119` | `#F1E6DB` |
| `perigo-wash` | `#2E1C19` | `#F3E4DD` |
| `patina-wash` | `#212822` | `#E2EADF` |
| `ouro-wash` | `#2F2718` | `#EEE8D8` |

Tinta de texto pequeno sobre washes no tema porcelana, onde os metais base ficam abaixo de 4,5:1: `cobre-ink #8F4A22`, `patina-ink #0F6247`, `perigo-ink #A32F39`, `ouro-ink #6E500D`, `zinco-ink #3F6B63`. No tema tinta, cada `*-ink` é igual ao metal base.

Texto sobre botão de ouro: `#0B0A08` (tinta) e `#FFFDF7` (porcelana). Texto sobre botão de zinco: idem.

## Typography

- Estrutura (display e corpo): `Inter, "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif`. Entregue por webfont com esse fallback.
- Máquina: `"JetBrains Mono", "Cascadia Code", Consolas, monospace`. Caminhos, tamanhos, IDs de regra, horários, chips.
- Intenção humana: `Georgia, "Iowan Old Style", "Palatino Linotype", "Book Antiqua", serif`, sempre itálico e curto.
- Escala (px): página 28 · seção 16–20 · corpo 14 · UI densa 13 · meta 12 · micro 11 · métrica focal 44.
- Altura de linha: 1.15 títulos, 1.45 UI, 1.55 leitura.
- Números sempre `tabular-nums`. Sem tracking negativo agressivo; títulos no máximo `-.01em`.

## Spacing & layout

- Escala: 4 · 8 · 12 · 16 · 20 · 24 · 32 · 40 · 48 px.
- Shell: navegação lateral de 232 px + barra superior de 56 px; conteúdo até 1440 px.
- Grid de painel: 12 colunas, gutter 16 px.
- Painel de detalhe lateral: 360 px; abaixo de 1180 px vira folha inferior.
- Breakpoints: 860 px (navegação vira faixa de ícones no topo) e 1180 px (detalhe vira folha).
- Alvos de toque no celular: mínimo 44 px.

## Radius & depth

- Raios: 3 px (IDs de regra) · 6 px (botões, campos) · 10 px (painéis, modais) · 999 px (chips).
- Estratégia de profundidade: **borders-only**. Separação por borda de 1 px (`linha`, `linha-2`) e troca de superfície; sem sombras. Overlays usam `scrim` e superfície `solido` com `linha-2`.

## Motion

- Duração: 120 ms para feedback de estado, 220 ms para transições de layout; easing `cubic-bezier(.2, .7, .2, 1)`.
- Entradas: fade de scrim e subida curta (8 px) de toasts.
- O segmento de projeção da régua desliza em largura ao marcar itens; o progresso de varredura avança em zinco.
- `prefers-reduced-motion`: animações e transições vão a 0 ms; shimmer de carregamento fica estático.

## Signature moves

1. **A Régua do C:**: a faixa do espaço livre desenhada sobre a Pauta (cinco linhas de 1 px a cada 8 px), com as marcas de aviso em cobre e crítico em perigo, o traço de agora em marfim e o ganho dos itens marcados projetado em zinco.
2. **Batuta (eyebrow):** traço de 26×2 px que nasce do nada (`linear-gradient(90deg, transparent, currentColor)`) antes de rótulos mono de contexto; nunca acima de um título.
3. **Gate em ouro com intenção em serif:** o único botão de ouro do app confirma o lote, acompanhado de uma frase curta em serif itálico ("Você decide o que sai.").

## Anti-goals

- Nada de visual de "otimizador milagroso" de PC: sem velocímetro, nota de saúde de 0 a 100, foguete ou "turbo".
- Nada de botão único "Limpar tudo" sem revisão.
- Nenhum azul estrutural e nenhum neon sobre preto; nada de cyan `#00B5FF`, violet `#AA56FF`, coral `#FF796D`, amber `#FFB84D` ou mint `#55E6B2`.
- Ouro nunca é a cor do produto; serif nunca na máquina; mono nunca na intenção.
- Rejeitados como padrão genérico: parede de cards iguais, gradiente decorativo de "dashboard de IA", sombras empilhadas.

## Component structure notes

None — identity-only.

## Provenance

- 1 documento de design system (markdown) e 2 arquivos de tokens (CSS e JSON) fornecidos pelo dono, copiados para `references/identity/`. Nenhuma imagem.
- Decisões do dono nesta sessão: material do produto **Zinco** (novo, `#9FBDB6` / `#3F6B63`).
- Derivações registradas: washes opacos (mistura sobre `superficie`) e tintas `*-ink` para texto pequeno no tema porcelana, para manter contraste mínimo de 4,5:1. Profundidade fixada em borders-only pelo registro Technical.
- Padrões de componentes provados pelo protótipo ainda não entram aqui: consolidação pendente da aceitação visual do dono.
- **Promovida a identidade do projeto em 2026-12-04** pelo @refiner da feature `resource-pressure-guard`, por decisão explícita do dono (finding F13 aceito na rodada 1: "Reusar a identidade do app com escopo de projeto"). Conteúdo idêntico ao registro da `c-drive-space-guard`, que continua sendo o registro daquela feature. Os valores batem com o sistema já implementado em `src/lib/styles/tokens.css` e `src/lib/styles/app.css`.
