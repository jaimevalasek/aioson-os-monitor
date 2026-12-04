# Refinement Report — c-drive-space-guard

- Source briefing: .aioson/briefings/c-drive-space-guard/briefings.md
- Feedback: .aioson/briefings/c-drive-space-guard/refinement-feedback.applied-round1.json
- Source hash: 392ed716d2e5f944a94e3f711202ef1d428309d0b82fa728b1abbadbed51a03a
- Applied hash: 4111bccb7dd027da15fbb5ea0bb7a724a3284c912d2e49400329059fd764d0e6
- Status: applied
- Round: 1
- Confirmation: explicit
- Next action: build_prototype
- Approved review authority: binding

## Approved Review Decisions

- F1 [structured_selection] open-questions: provider-selector-claude-default — Seletor, Claude Code padrão, fallback encadeado
- F2 [structured_selection] open-questions: rules-builtin-plus-ignore — Catálogo embutido + 'ignorar sempre' + protegidos
- F3 [structured_selection] proposed-solution: ai-auto-on-warning — Automática ao cruzar o aviso
- F4 [legacy_recommendation] themes: legacy-recommendation — Adicionar ao Tema 5: imediatamente antes de remover ou mover, cada item é revalidado (existe, a regra ainda casa, não está protegido, o projeto não está ativo). Se falhar, o item é pulado e o motivo aparece no resultado do lote. Isso sustenta PROM-010.
- F5 [legacy_recommendation] themes: legacy-recommendation — Adicionar ao Tema 5: a quarentena faz, por item, copiar → verificar → só então apagar a origem. 'Cancelar' para entre itens e mantém o que já foi feito. Ao reabrir, o app retoma ou desfaz o item interrompido e mostra o estado do lote.
- F6 [legacy_recommendation] themes: legacy-recommendation — Descrever o fluxo do Docker em etapas explícitas: prune (Docker rodando) → confirmar a parada mostrando os containers em execução → compactar → oferecer reiniciar. O @product deve citar o procedimento pesquisado na pergunta 7 antes de fechar os critérios de aceite da compactação.
- F7 [legacy_recommendation] risks: legacy-recommendation — Registrar como requisito: toda chamada de IA do app usa `claude -p --no-session-persistence` ou `codex exec --ephemeral`. Marcar a pergunta 11 como resolvida.
- F8 [structured_selection] open-questions: sessions-quarantine-30d — Quarentena após 30 dias
- F9 [structured_selection] open-questions: scope-dev-plus-catalog — C:\dev + locais do catálogo | rationale: wsl, docker, appData do windows, lugares que geralmente acumula lixo, pesquisar para fazer a lista e regras
- F10 [legacy_recommendation] open-questions: legacy-recommendation — Padrões propostos (todos configuráveis): aviso 15 GB livres; crítico 5 GB; leitura do espaço a cada 60 s; quarentena em D:\CleanDev\quarantine com retenção de 7 dias. Se o D: estiver indisponível, itens 'incerto' são pulados, nunca apagados de vez.
- F11 [legacy_recommendation] themes: legacy-recommendation — Fixar no Tema 5: (a) a regra define a categoria; a IA pode rebaixar (apagar → quarentena → manter), mas nunca promover. (b) O app roda sem admin; a elevação UAC é pedida só para C:\Windows\Temp e para a compactação do .vhdx. (c) Projeto ativo = commit ou arquivo modificado nos últimos 14 dias; nunca vem pré-selecionado.
- F12 [legacy_recommendation] themes: legacy-recommendation — A lista por regras aparece assim que a varredura termina; as explicações da IA chegam depois e atualizam os itens. Com timeout (ex.: 120 s), a lista segue sem IA e mostra o aviso 'revisão por IA indisponível'.
- F13 [structured_selection] proposed-solution: regen-cost-in-ai-schema — Incluir na resposta da IA
- F14 [structured_selection] proposed-solution: growth-diagnostic-later — Deixar para depois do MVP
- F15 [structured_selection] identified-gaps: identity-intent — Consolidar a partir do protótipo aprovado | rationale: Local do design system identity arquivos "C:\dev\aioson-com\.aioson\explorations\aioson-ecosystem-identity\runs\variant-d\design-dna"

## Approved Source References

- .aioson/briefings/c-drive-space-guard/briefings.md#open-questions item 2
- claude --help: -p, --output-format, --json-schema
- codex exec --help: --sandbox read-only, --output-schema
- PROM-009
- .aioson/briefings/c-drive-space-guard/briefings.md#open-questions item 9
- .aioson/briefings/c-drive-space-guard/expansion-scout.md#missing-management-surfaces
- .aioson/briefings/c-drive-space-guard/briefings.md#risks item 6
- .aioson/briefings/c-drive-space-guard/briefings.md#context D-04
- PROM-002
- .aioson/context/features/c-drive-space-guard/reviews/reports/briefing-2b06dcf442e494aa-f24545cdf979052a.json REVIEW-BRF-002
- PROM-010
- .aioson/briefings/c-drive-space-guard/expansion-scout.md#operational-surface-map
- REVIEW-BRF-003
- docker system df (2026-12-03): 18 containers, 8 ativos
- REVIEW-BRF-004
- claude --help: --no-session-persistence
- codex exec --help: --ephemeral
- .aioson/briefings/c-drive-space-guard/briefings.md#open-questions item 12
- robocopy /L: .codex\sessions 5649 MB; .claude\projects 4469 MB
- PROM-003
- PROM-006
- Get-PSDrive (2026-12-03): C: 40,1 GB livres; D: 840,9 GB livres
- .aioson/briefings/c-drive-space-guard/briefings.md#themes Tema 3
- .aioson/briefings/c-drive-space-guard/expansion-scout.md#possibility-map
- .aioson/context/project.context.md design_skill: interface-design

## Findings

- F1 [pending-decision/high/blocking] (accepted) open-questions: Pergunta 2 (provedor de IA) define qual CLI o app integra, os critérios de aceite de fallback e a tela de configurações. Os dois estão instalados: Claude Code 2.1.322 e Codex CLI 0.173.0, ambos com execução headless e saída validada por JSON Schema.
- F2 [pending-decision/high/blocking] (accepted) open-questions: Pergunta 9 (regras próprias do usuário) muda o conjunto de objetos gerenciáveis do MVP. Se entrar, 'Regra de limpeza do usuário' vira objeto Core com criar/listar/editar/excluir, validação de padrão e estados de erro, e a classificação pode subir de SMALL para MEDIUM.
- F3 [pending-decision/medium] (accepted) proposed-solution: O briefing diz que ao cruzar o aviso a análise roda em segundo plano (D-04), mas não diz se isso inclui a chamada de IA. Cada chamada consome cota da assinatura (Risco 6) e pode levar dezenas de segundos.
- F4 [gap/high] (accepted) themes: Entre a varredura, a revisão da IA e o clique de confirmação, um candidato pode mudar: o projeto volta a ser ativo, o caminho é protegido, o tamanho muda ou um arquivo fica em uso. O Tema 5 não exige conferir de novo antes de remover.
- F5 [gap/medium] (accepted) themes: Cancelar ou interromper um lote (app fechado, queda de energia) não está descrito, em especial a cópia entre discos para a quarentena. Um item copiado pela metade pode ficar inconsistente nos dois lugares.
- F6 [gap/medium] (accepted) themes: No Tema 6, o prune precisa do Docker rodando e a compactação do .vhdx precisa do Docker e do WSL parados. Hoje há 8 containers ativos (docker system df). Desligar sem aviso derruba serviços em uso. O procedimento de compactação ainda não foi pesquisado (pergunta 7).
- F7 [risk/medium] (accepted) risks: Risco 4 (a própria IA gerar lixo) e a pergunta 11 têm resposta verificável na máquina: `claude --help` oferece `--no-session-persistence` (sessões não são gravadas em disco) e `codex exec --help` oferece `--ephemeral` (roda sem persistir arquivos de sessão).
- F8 [pending-decision/medium] (accepted) open-questions: Pergunta 12: as transcrições do Codex (`.codex\sessions`, 5,65 GB) e do Claude Code (`.claude\projects`, 4,47 GB) são histórico, não cache. Dentro de `.claude\projects` há pastas `memory/` que nunca podem sair.
- F9 [pending-decision/low] (accepted) open-questions: Pergunta 1: o escopo da varredura afeta o tempo de varredura (medir C:\dev com du levou minutos; há 73 node_modules) e o volume de metadados enviados à IA.
- F10 [ambiguity/low] (accepted) open-questions: Perguntas 3 e 4 pedem valores padrão. Sem eles, o @product teria de inventar números para os critérios de aceite.
- F11 [ambiguity/medium] (accepted) themes: Perguntas 5, 6 e 13 tratam das salvaguardas de seleção e execução: quem define a categoria de um item, quando o app pede elevação e o que conta como projeto ativo. O briefing propõe respostas, mas elas ainda aparecem como perguntas em aberto.
- F12 [gap/low] (accepted) themes: O Tema 3 cobre a IA indisponível, mas não a IA lenta. Uma chamada headless pode levar de dezenas de segundos a minutos, e no estado crítico o usuário não deveria esperar por ela.
- F13 [scope-suggestion/low] (accepted) proposed-solution: Candidato do expansion-scout: mostrar o 'custo de regenerar' de cada item (ex.: 'o próximo cargo build do aioson-play recompila do zero'). Hoje o medo de apagar o target de 19,6 GB vem justamente de não saber esse custo.
- F14 [scope-suggestion/low] (accepted) proposed-solution: Candidato do expansion-scout (Optional V1): um diagnóstico de 'quem encheu o C:', com o crescimento por fonte entre leituras. Também serviria para medir a velocidade de recrescimento dos caches, que ainda não foi medida (REVIEW-BRF-005), e recalibrar os limites padrão.
- F15 [pending-decision/low] (accepted) identified-gaps: A superfície é visível (bandeja, painel, fila de revisão, quarentena, configurações) e ainda não há identidade visual registrada. Salvar cores, tipografia, espaçamento e regras de componentes evita refazer a cada tela nova.

## Applied Changes

- proposed-solution: text changed
- themes: text changed
- risks: text changed
- identified-gaps: text changed
- open-questions: text changed

## Skipped Changes

- None

## Unresolved Comments

- None

## Blocking Items

- None
