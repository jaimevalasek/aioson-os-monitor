# Refinement Report — resource-pressure-guard

- Source briefing: .aioson/briefings/resource-pressure-guard/briefings.md
- Feedback: .aioson/briefings/resource-pressure-guard/refinement-feedback.applied-round1.json
- Source hash: 6921c605855afd54fec6077150922a89fcf8a1c621e9881176bee156c18d0bd3
- Applied hash: a39c4ede7ced038e04385f9b519cfff652dd42567f9f4347e6e03266c0075d7f
- Status: applied
- Round: 1
- Confirmation: explicit
- Next action: build_prototype
- Approved review authority: binding

## Approved Review Decisions

- F1 [structured_selection] themes: away-duration-or-return — Duração ou 'até eu voltar'; atividade pergunta
- F2 [structured_selection] themes: pause-to-let-other-finish — Pausar um para o outro terminar
- F3 [structured_selection] themes: emergency-kill-newest — Emergência: encerrar o trabalho pesado mais novo | rationale: Acho que tem que encerrar os processos que estão trabando o computador, acontece as vezes que processos podem ser encerrados e avisar a sessão que iniciou que geralmente vai ser de algum projeto rodando harness dentro do play para diminuir o uso tanto memoria quanto processamento, e como o app poderá usar o Claude Code ou Codex daí fica uma inteligencia para resolver esses problemas sem pedir permissão com a meta de não travar o computador, a meta deste app é deixar o computador saudável funcionando tudo sem travar ou excesso de uso daí tem que pensar nisso de forma efitiva para que o app realmente seja útil e por motivo de preocupação burra deixar o computador travar e parar os serviços entende? | Esclarecido na conversa do @refiner (2026-12-04): a nota substitui a opção marcada antes. Emergência nos dois modos, com 15 s para cancelar quando o dono está presente. O alvo é a árvore culpada (a que mais usa ou mais cresce em memória), não necessariamente a mais nova, e nunca itens da lista "nunca tocar".
- F4 [structured_selection] open-questions: report-now-remote-later — Relatório na volta; celular depois
- F5 [structured_selection] identified-gaps: protect-play-dbs-agents — Play, bancos e CLIs de agente
- F6 [structured_selection] proposed-solution: preventive-on — Ligado por padrão, com opção de desligar
- F7 [structured_selection] themes: ai-after-reflexes-below-95 — Depois dos reflexos, abaixo de ~95% | rationale: No caso de memoria entrar em 95% já crítico o windows já começa tomar providencias extremas deixando o PC lento e seria interessante em 90% já o processador em 100% por muito tempo e quem sabe super aquecimento e espaço em disco sempre vai ter arquivos que quando deletados não vai afetar o funcionamento do PC sempre tem arquivos inúteis ou caches que sempre são gerados automaticos que nunca são deletados que podem ser deletados sem pedir permissão
- F8 [structured_selection] identified-gaps: flight-recorder-mvp — Entra no MVP
- F9 [legacy_recommendation] themes: legacy-recommendation — Definir no Tema 3. Órfão: processo cujo pai já morreu (conferido pelo horário de criação), com executável numa lista de ferramentas de dev e cwd ou comando sob C:\dev, ocioso há mais de N minutos. Esquecido: dev server (vite, next, node com porta aberta) cuja árvore não tem mais terminal vivo do Play, há mais de N minutos. Duplicado: mesmo executável, mesmo comando e mesmo cwd rodando mais de uma vez; o alvo é a cópia mais antiga e ociosa, e builds do Cargo no mesmo target não contam. Toda morte automática vai para o log com o motivo.
- F10 [legacy_recommendation] open-questions: legacy-recommendation — Padrões para o @product, todos configuráveis:
- Memória crítica com carga física ≥ 90% ou commit ≥ 90% do limite; atenção a partir de 80%.
- CPU saturada com ≥ 90% por 60 s contínuos.
- Histerese de 5 pontos e leitura a cada 2 s.
- Processos fora do Play aparecem só como informação, com nome e memória.
- No modo ausente, a limpeza do regenerável já começa no nível de aviso (~15 GB livres).
- Validar com um build real do aioson-play (pergunta 2).
- F11 [legacy_recommendation] risks: legacy-recommendation — Antes de o @planner fechar as fases, rodar um spike curto e registrar o resultado em researchs/:
- suspender por 2 a 5 min um cargo build sob cada agente;
- aplicar as quatro ações num node de teste com o Kaspersky ativo;
- ler o estado do EcoQoS depois de aplicado.
O resultado decide os critérios do degrau 2 e do Efficiency mode.
- F12 [structured_selection] themes: health-tab-plus-home-strip — Nova aba 'Saúde' + faixa no Painel
- F13 [legacy_recommendation] identified-gaps: legacy-recommendation — Reusar a identidade do app com escopo de projeto: o protótipo desta feature parte de src/lib/styles/tokens.css e do identity.md da c-drive-space-guard, e o manifesto registra a decisão 'reuse'. O protótipo e o manifesto da c-drive-space-guard não são reaproveitados; este briefing terá os seus.
- F14 [legacy_recommendation] themes: legacy-recommendation — Acrescentar ao Tema 5: a limpeza automática do disco espera a pressão de memória e CPU voltar ao normal antes de começar, a menos que o disco esteja no nível crítico (5 GB). Nesse caso, roda com I/O em baixa prioridade.

## Approved Source References

- .aioson/briefings/resource-pressure-guard/briefings.md
- PROM-006
- .aioson/briefings/resource-pressure-guard/briefings.md#tema-5-modo-ausente
- researchs/windows-process-pressure-relief-2026/summary.md
- PROM-008
- .aioson/briefings/resource-pressure-guard/solution-options.md#option-c-fila-de-trabalhos-pesados-semáforo-por-suspensão
- PROM-010
- PROM-011
- PROM-005
- .aioson/briefings/resource-pressure-guard/expansion-scout.md
- .aioson/briefings/resource-pressure-guard/briefings.md#context
- PROM-003
- PROM-012
- .cargo/config.toml
- PROM-009
- .aioson/briefings/resource-pressure-guard/briefings.md#tema-6-ia-conselheira-r-03
- C:/dev/aioson-play/src-tauri/src/process_util.rs
- .aioson/briefings/resource-pressure-guard/briefings.md#open-questions
- .aioson/briefings/resource-pressure-guard/briefings.md#risks
- src/lib/components/AppNav.svelte
- src/routes/+page.svelte
- .aioson/rules/management-home-widgets.md
- src/lib/styles/tokens.css
- .aioson/briefings/c-drive-space-guard/identity.md
- PROM-007

## Findings

- F1 [pending-decision/high/blocking] (accepted) themes: O Tema 5 diz que o modo ausente é ligado na bandeja, mas não diz como ele termina nem o que acontece quando o Windows reinicia sozinho de madrugada (pergunta 1). É o modo que dá ao app autoridade para encerrar processos e apagar arquivos sem confirmação. Se ficar esquecido ligado, vira o comportamento padrão sem o dono saber. Se desligar cedo demais, a madrugada fica sem proteção.
- F2 [pending-decision/high/blocking] (accepted) themes: O degrau 2 do Tema 3 pausa 'por pouco tempo' a árvore que mais cresce. A pesquisa mostra que suspender não devolve memória, só congela o crescimento. Quando a pausa curta acaba, o processo volta a crescer e a memória volta ao mesmo ponto. A pausa só alivia de verdade quando há dois ou mais trabalhos pesados disputando a RAM: congelar um deixa o outro terminar e liberar memória. Só que aí a pausa pode durar minutos, e um comando parado parece travado para o agente (pergunta 4, risco 1). A decisão R-01 escolheu 'pausar por pouco tempo' sem esse detalhe.
- F3 [gap/medium] (accepted) themes: O briefing não diz o que acontece quando a escada se esgota no modo ausente: freio aplicado, pausa feita, nenhum órfão para encerrar e a memória ainda subindo para 100%. Com o R-01 (nunca encerrar trabalho ativo sozinho), o resultado é o travamento que a feature quer evitar (PROM-010). E aí todos os agentes param, não só um. Essa consequência precisa estar escrita para você decidir sabendo dela.
- F4 [pending-decision/medium] (accepted) open-questions: A PROM-005 promete 'notificar em tempo real para a gente tomar providência'. No modo ausente, porém, a notificação do Windows não chega a quem saiu de casa ou está dormindo (risco 10, pergunta 9). Hoje o único retorno é o relatório da ausência, visto na volta.
- F5 [pending-decision/medium] (accepted) identified-gaps: A lista 'nunca tocar' não tem padrão definido (pergunta 13). Medido hoje sob o Play: 9 postgres, 2 mysqld e 7 claude.exe (2,4 GB). Encerrar um banco no meio de uma escrita pode corromper dados. Um claude.exe que parece órfão pode ser um agente vivo cujo terminal intermediário morreu.
- F6 [scope-suggestion/medium] (accepted) proposed-solution: Freio preventivo: compiladores e test runners do Play já nascem em prioridade abaixo do normal, antes de qualquer pressão. Segundo a pesquisa, os filhos criados depois herdam essa prioridade. Antes: a CPU satura, a interface trava e só então o app freia. Depois: o Windows e o Play continuam responsivos durante qualquer build, e o build ainda usa toda a CPU ociosa. O dono já aceitou builds mais lentos quando fixou jobs = 4 no Cargo. O custo é o build ficar um pouco mais lento quando disputa CPU com um app em primeiro plano.
- F7 [pending-decision/medium] (accepted) themes: O Tema 6 manda chamar a IA quando o crítico persiste, mas cada claude.exe medido usa de 0,3 a 0,7 GB. Chamar a IA com a memória a 96% piora o pico que ela deveria aliviar (pergunta 7).
- F8 [scope-suggestion/medium] (accepted) identified-gaps: Gravador de voo: o app guarda em disco os últimos ~10 minutos de amostras (sistema e as 5 árvores mais pesadas). Depois de um travamento ou reinício, o painel mostra o que subiu antes. Antes: ninguém sabe o que travou a máquina, e não há linha de base para medir o resultado prometido na PROM-010. Depois: a causa fica identificada e os limiares podem ser calibrados com dados. O custo é uma escrita pequena e contínua em disco.
- F9 [ambiguity/medium] (accepted) themes: No modo ausente, o degrau 3 autoriza encerrar 'órfãos, dev servers esquecidos e duplicados' sem confirmação. Só 'órfão' tem um rascunho de definição (Tema 2). 'Esquecido' e 'duplicado' não têm nenhuma. Além disso, dois cargo build no mesmo target já se serializam pelo lock do próprio Cargo. Encerrar o 'duplicado' mataria o build que rodaria em seguida.
- F10 [ambiguity/low] (accepted) open-questions: As perguntas 2, 3, 6 e 11 têm resposta padrão possível e não precisam de decisão sua. Sem os valores escritos, porém, o @product vai inventá-los.
- F11 [risk/medium] (accepted) risks: Três comportamentos de que a escada depende não foram testados nesta máquina: (1) se um agente do Claude Code ou do Codex aborta quando um comando fica suspenso por minutos; (2) se o Kaspersky (avp.exe, ativo) alerta ou bloqueia mudança de prioridade, EcoQoS, suspensão e encerramento de processos de terceiros; (3) se o EcoQoS aplicado de fora persiste. As páginas consultadas não respondem nenhum dos três.
- F12 [pending-decision/medium] (accepted) themes: Hoje a navegação (src/lib/components/AppNav.svelte) tem Painel, Revisão, Docker, Quarentena, Histórico e Configurações. O Painel (src/routes/+page.svelte) é 'Espaço do C:', com widgets de atenção e maiores fontes, e a marca diz 'guardião do C:'. O Tema 7 cita uma tela 'Saúde' sem dizer onde ela entra. A regra de painel de gestão pede de 3 a 6 widgets com um foco dominante, e isso muda o protótipo.
- F13 [gap/low] (accepted) identified-gaps: As telas novas precisam de protótipo antes da aprovação, e este briefing não tem identity.md próprio. O app já tem uma identidade implementada, 'Tinta & Ouro + Zinco', em src/lib/styles/tokens.css. Ela veio do protótipo aprovado da c-drive-space-guard (.aioson/briefings/c-drive-space-guard/identity.md). Criar outra identidade para uma parte do mesmo app quebraria a consistência.
- F14 [gap/low] (accepted) themes: No modo ausente, a limpeza automática do disco (Tema 5) pode coincidir com um episódio crítico de memória ou CPU. Apagar um target de vários GB ou mover itens para a quarentena gera muito I/O e algum uso de memória, o que piora a pressão justamente na hora errada.

## Applied Changes

- context: text changed
- proposed-solution: text changed
- themes: text changed
- risks: text changed
- identified-gaps: text changed
- sources: text changed
- open-questions: text changed

## Skipped Changes

- None

## Unresolved Comments

- None

## Blocking Items

- None
