---
slug: resource-pressure-guard
created_at: 2026-12-04
updated_at: 2026-12-04
source_plans: ["conversational"]
---

# Briefing: Guardião de memória e CPU com modo ausente (Clean Dev)

## Context

O dono usa o AIOSON Play para rodar agentes (Claude Code e Codex) que compilam (Cargo/Rust), testam (Playwright, `cargo test`, testes Node), sobem dev servers e bancos locais. Às vezes vários desses trabalhos rodam ao mesmo tempo. A memória chega perto de 100%, os 16 threads do processador ficam saturados, o Windows fica lento e chega a travar. O dono também deixa o PC implementando sozinho enquanto dorme ou sai. Nessas horas, um travamento ou um `C:` cheio interrompe a implementação e ninguém está lá para reagir.

**Relação com a feature atual.** A `c-drive-space-guard` (monitor do `C:`, catálogo de limpeza, revisão por IA, quarentena e bandeja) está em implementação em outra sessão e quase pronta. Este briefing é uma **feature separada**. Ela reaproveita a infraestrutura daquela (bandeja, monitor, configurações, revisor por IA e executor de limpeza) e acrescenta duas coisas: o monitoramento de memória e CPU com alívio dos processos do Play, e um **modo ausente** que também age sobre o disco. Nenhum artefato da `c-drive-space-guard` é alterado aqui.

**Fotografia da máquina em 2026-12-04 (medida nesta sessão, somente leitura):**

| Item | Valor |
|---|---|
| RAM | 31,9 GB (61,7% em uso no momento) |
| Commit | 37,8 GB de 50,9 GB de limite (pagefile de 19 GB no `D:`) |
| CPU | AMD Ryzen 7 5700, 8 núcleos / 16 threads |
| Raiz do Play | `aioson-play.exe` (pid 3916) com **71 descendentes**, somando ~4,7 GB de working set |
| Maiores grupos sob o Play | 7 `claude.exe` (2,4 GB), 6 `msedgewebview2.exe` (0,8 GB), 11 `node.exe` (0,8 GB), 9 `postgres.exe`, 2 `mysqld.exe`, 9 `bash.exe`, 19 `conhost.exe`, 3 `powershell.exe`, 2 `wsl.exe` |
| Fora da árvore do Play | `vmmemWSL` com 6,1 GB privados (VM do WSL/Docker), Chrome (~2 GB em várias abas) e o antivírus Kaspersky (`avp.exe`, 0,66 GB) |
| Órfãos | Nenhum processo de dev com o processo pai já morto no momento da medição |

**Paliativos que o dono já aplicou (evidência de que o problema é real e recorrente):**
- `.cargo/config.toml` deste projeto: `jobs = 4` e `CMAKE_BUILD_PARALLEL_LEVEL = 4`, com o comentário "o dono roda o AIOSON Play na mesma máquina".
- `%USERPROFILE%\.wslconfig`: `memory=6GB`, `swap=4GB` e `autoMemoryReclaim=dropCache`.
- São limites fixos. Desperdiçam capacidade quando a máquina está ociosa e não cobrem `node`, Playwright nem a soma de vários agentes.

**Como o Play cria e encerra processos (código em `C:\dev\aioson-play\src-tauri\src\process_util.rs` e `harness.rs`, somente leitura):** o Play cria filhos via `cmd /C` e encerra árvores com `taskkill /T`. Não usa job objects. O próprio código comenta que `TerminateProcess` sozinho deixa `npm`/`node` órfãos. Por isso processos que o Play esqueceu podem existir mesmo sem aparecer na medição de hoje.

**O que o Clean Dev já tem (código atual):** `src-tauri/src/monitor/` (`disk.rs`, `crossing.rs`, `tray.rs`), `settings/`, `scan/walker.rs` e as rotas Svelte de painel, revisão, quarentena, histórico, Docker e configurações. O `Cargo.toml` ainda não tem crate para ler processos nem memória (por exemplo `sysinfo` ou `windows`).

**Mecanismos do Windows pesquisados** (`researchs/windows-process-pressure-relief-2026/summary.md`):
- Prioridade abaixo do normal é herdada pelos filhos criados depois.
- O EcoQoS ("Efficiency mode") pode ser aplicado a outro processo.
- Job objects aninhados e limite de CPU por job existem desde o Windows 8.
- `EmptyWorkingSet` só tira páginas da RAM e não libera memória comprometida.

Conclusão: para CPU há freios sem perda de trabalho. Para memória, o alívio real exige **pausar** (o crescimento para, mas nada é devolvido) ou **encerrar** processos.

**Decisões do dono nesta sessão (2026-12-04):**
- R-01 **Autoridade sobre processos no modo ausente:** frear (prioridade baixa e Efficiency mode), pausar e encerrar órfãos, dev servers esquecidos e duplicados. **Revisado na rodada 1 de refinamento:** em emergência, com a máquina prestes a travar, o app também encerra o processo culpado, mesmo que seja o build ou teste ativo de um agente, e avisa a sessão que o iniciou. Vale nos dois modos. Nas palavras do dono, a meta é o PC nunca travar, e não deixar o computador travar e parar os serviços por preocupação excessiva.
- R-02 **Disco sem confirmação:** apagar sem confirmação só o que é **regenerável** (caches e builds que se recriam, nunca o que um processo do Play está usando). Os itens incertos continuam esperando o dono. **Ampliado na rodada 1 de refinamento:** vale nos dois modos, presente e ausente, como opção das configurações ligada por padrão. Isso abre uma exceção à regra "nunca apagar sozinho" (PROM-010 da `c-drive-space-guard`) só para a categoria regenerável. Incertos e protegidos continuam com confirmação.
- R-03 **Papel da IA:** as regras agem e a IA aconselha. Os reflexos locais reagem em segundos. Claude Code/Codex recebem um retrato dos processos e escolhem ações de uma lista fechada, que o app valida e executa. É o mesmo padrão D-01/F11 da `c-drive-space-guard`.
- R-04 **Modo presente:** as ações que não perdem trabalho (prioridade baixa e Efficiency mode nos processos do Play) são aplicadas automaticamente, com aviso e "desfazer". Pausar e encerrar pedem confirmação. **Rodada 1:** na emergência, o app avisa "Encerrando X em 15 s" com o botão "Cancelar" e, sem resposta, encerra.

## Problem

**JTBD:** Quando o Play roda vários agentes compilando e testando ao mesmo tempo, principalmente quando deixo o PC implementando sozinho, eu quero que alguém vigie memória, CPU e disco e alivie a pressão dos processos que o Play levantou antes de o Windows travar, **para que as implementações cheguem ao fim sem eu precisar estar na frente do computador e sem perder o trabalho dos agentes.**

Dor atual:
- **Travamento sem aviso.** A memória chega perto de 100%, o Windows começa a paginar sem parar e congela. O dono só percebe quando a máquina já não responde. Sozinho, o PC fica travado até alguém voltar.
- **CPU saturada.** Compilações e testes paralelos ocupam os 16 threads e a interface do Windows (e do próprio Play) fica sem resposta.
- **Culpado difícil de achar.** O Gerenciador de Tarefas mostra "node ×11" e "claude ×7" sem dizer qual agente, projeto ou comando é cada um. São 71 processos sob o Play.
- **Paliativo estático.** `jobs = 4` no Cargo e `memory=6GB` no WSL valem sempre, deixam a máquina subutilizada quando há folga e não cobrem `node`/Playwright nem a soma de vários agentes simultâneos.
- **Ausência sem rede de proteção.** De madrugada não há quem pause um build, mate um processo esquecido ou libere espaço. Uma implementação de horas para no meio por um travamento ou por falta de espaço.

Custo de não agir: horas de implementação autônoma perdidas, reinício forçado com risco de corromper estado (bancos locais, arquivos em escrita) e a necessidade de vigiar a máquina, que é exatamente o que o modo autônomo do Play deveria eliminar.

## Proposed solution

Direção recomendada: **Opção A** de `solution-options.md`, com reflexos por regras, IA conselheira e modo ausente. Ela bate com R-01 a R-04. As opções B (governador preventivo por job object) e C (fila de trabalhos pesados) ficam visíveis como alternativas ou complementos, e o @product decide o escopo final.

Fluxo proposto:

1. **Medir.** O núcleo Rust lê a cada poucos segundos a carga de memória física, o commit em relação ao limite e o uso total de CPU. Para a árvore do Play também lê RAM, CPU, idade e crescimento por processo. A árvore parte de `aioson-play.exe` e segue os PIDs pais, conferindo o horário de criação para não confundir PIDs reutilizados. Os órfãos do Play são detectados pelo pai morto mais o comando ou a pasta sob `C:\dev`. A leitura é leve e roda no núcleo, não na WebView, para continuar funcionando quando a máquina já está sob pressão.
2. **Classificar.** Os estados são normal, atenção e crítico. Memória: atenção a partir de 80% e crítico a partir de **90%** (pedido do dono), configuráveis. **Emergência** a partir de 95% sustentado: o dono observa que a 95% o Windows já está em estado extremo, então o app age desde os 90% para não chegar lá. CPU: "saturada" só quando o uso fica alto por um tempo contínuo (padrão: ≥ 90% por 60 s; ver pergunta 2), porque um build pinar a CPU por alguns segundos é normal. Há histerese para não alternar de estado a cada leitura.
3. **Atribuir.** Os processos do Play são agrupados em **árvores de trabalho**: cada filho direto do Play com seus descendentes, nomeado pela pasta do projeto (cwd) e pelo comando (`cargo build`, `playwright test`, `vite`, `claude`). Por árvore o app mostra RAM, CPU, tempo de vida e taxa de crescimento.
4. **Agir em degraus (escada de alívio).** Ver Tema 3. Antes de qualquer pressão já age o **freio preventivo** (ligado por padrão): compiladores e test runners do Play nascem em prioridade abaixo do normal. A ordem vai da ação sem perda à destrutiva. Cada ação é registrada e pode ser desfeita quando for reversível. As ações sem perda são revertidas sozinhas quando a pressão some.
5. **Notificar em tempo real.** O ícone da bandeja muda de estado e uma notificação do Windows diz o que está pesando e o que foi feito, com botões "Desfazer" e "Ver detalhes". As notificações são agrupadas por episódio, uma por cruzamento e não uma por leitura. Quando o app encerra ou pausa trabalho de um agente, também avisa a sessão do harness que o iniciou, com o motivo e o que fazer (mecanismo na pergunta 15).
6. **Aconselhar com IA (R-03).** Se o estado continua crítico depois do freio e a memória está abaixo de ~95% (uma chamada por episódio, nos dois modos), um retrato dos processos vai para `claude -p` ou `codex exec` em modo somente leitura e sem persistir sessão. O retrato leva só metadados: nomes, árvore, RAM, CPU, idade e comandos com segredos removidos. A IA responde em JSON validado por schema, escolhendo ações de uma lista fechada, que inclui encerrar o processo culpado quando a emergência já foi declarada pela regra. O app confere cada ação contra os limites do modo atual (a IA não pode subir de degrau) antes de executar, e executa sem pedir permissão o que passar. Sem IA disponível, valem só as regras.
7. **Modo ausente (R-01).** O dono liga pela bandeja ("Estou saindo", por N horas ou até voltar). Quando o app detecta teclado ou mouse, abre o relatório e pergunta se desliga. O modo sobrevive a um reinício do Windows até o fim da duração. Com ele ligado, o app pausa um trabalho pesado para outro terminar, encerra órfãos e esquecidos e, na emergência, o processo culpado, tudo sem confirmação. Ao voltar, o dono vê o **relatório da ausência**: picos, ações tomadas, espaço liberado e o que ficou esperando decisão.
8. **Limpar o regenerável sem confirmação (R-02 ampliado).** Nos dois modos, como opção ligada por padrão, ao cruzar o aviso de disco o app apaga os candidatos regeneráveis do catálogo da `c-drive-space-guard` e avisa. A limpeza espera a pressão de memória e CPU passar, salvo com o disco no crítico (Tema 8).
9. **Gravar.** O gravador de voo guarda os últimos ~10 minutos de amostras para explicar um travamento depois de reiniciar.
10. **Prevenir (opcional).** Um guia sugere limites globais mais inteligentes (`CARGO_BUILD_JOBS`, workers do Playwright, `.wslconfig`), com o mesmo padrão "guiar, não aplicar" usado para o Docker na `c-drive-space-guard`.

Decidido na rodada 1 de refinamento: o gravador de voo e o freio preventivo entram; a lista "nunca tocar" vem com padrões (Play, Clean Dev, bancos e CLIs de agente); a notificação no celular fica para uma versão seguinte; a pressão aparece numa aba nova "Saúde", com uma faixa compacta no Painel.

## Themes

### Tema 1: Medição e estados
- Métricas do sistema: carga de memória física (%), commit / limite de commit (%) e CPU total (%). O app distingue "RAM cheia" (travamento por paginação) de "commit no limite" (falhas de alocação e builds quebrando). Os dois disparam o crítico.
- Métricas por processo e por árvore: working set, memória privada, CPU (%), idade e crescimento (MB/min).
- Estados normal, atenção, crítico e emergência, com limiares configuráveis. Padrões da rodada 1: memória em atenção a partir de 80%; crítica com carga física ≥ 90% ou commit ≥ 90% do limite; emergência com ≥ 95% sustentado, ou com a escada esgotada e a memória ainda subindo acima de 90%. CPU saturada com ≥ 90% por 60 s contínuos; CPU em emergência com 100% por vários minutos mesmo depois do freio. Histerese de 5 pontos e leitura a cada 2 s.
- Superaquecimento da CPU entra como sinal se der para ler a temperatura sem driver nem elevação (pergunta 16).
- Gravador de voo (rodada 1): os últimos ~10 minutos de amostras (sistema e as 5 árvores mais pesadas) ficam em disco. Depois de um travamento ou reinício, a aba Saúde mostra o que subiu antes.
- Intervalo de leitura curto (segundos) e custo baixo. O monitor roda no núcleo Rust com prioridade normal ou acima e sem depender da WebView aberta.

### Tema 2: Atribuição aos processos do Play
- Raiz: `aioson-play.exe`. A árvore de descendentes é montada a partir dos PIDs pais, com o horário de criação do filho conferido contra o do pai (proteção contra PID reutilizado).
- Árvores de trabalho nomeadas pelo projeto (cwd) e pelo comando, que é o que o dono reconhece ("cargo build em aioson-play", "playwright test em clean-dev").
- Órfãos do Play: processos de ferramentas de dev (`node`, `cargo`, `rustc`, `playwright`, `chrome-headless-shell`, `esbuild`, etc.) cujo pai morreu e cujo comando ou cwd aponta para `C:\dev`. O código do Play admite que órfãos acontecem.
- Fora da árvore (`vmmemWSL`/Docker, Chrome, VS Code, antivírus): **só informação**, com nome e memória (padrão da rodada 1). Quando o culpado não é o Play, o app diz isso em vez de agir no lugar errado.
- Lista "nunca tocar" padrão (rodada 1): o próprio Play (`aioson-play.exe` e as WebViews dele), o Clean Dev, servidores de banco (`postgres`, `mysqld`, `redis`) e as CLIs de agente (`claude`, `codex`) nunca são pausados nem encerrados, nem na emergência. Quando órfãos, só aparecem no relatório. O freio de prioridade continua permitido. O dono pode acrescentar itens nas configurações.

### Tema 3: Escada de alívio e autoridade por modo

| Degrau | Ação | Reversível | Modo presente (R-04) | Modo ausente (R-01) |
|---|---|---|---|---|
| 1 | Prioridade abaixo do normal + Efficiency mode (EcoQoS) na árvore culpada | Sim, sozinho quando a pressão some ou pelo "desfazer" | Automático + aviso | Automático |
| 2 | Com dois ou mais trabalhos pesados ao mesmo tempo, pausar (suspender) o mais novo para o outro terminar; retoma quando a memória cai abaixo do nível de atenção ou no teto (padrão 5 min) | Sim | Pede confirmação | Automático, se o spike da pergunta 4 confirmar que o agente aguenta a espera |
| 3 | Encerrar órfãos, dev servers esquecidos e processos duplicados | Não | Pede confirmação | Automático |
| 4 | **Emergência:** encerrar a árvore culpada (o build ou teste que está travando a máquina, escolhido pela regra ou pela IA) e avisar a sessão que o iniciou | Não | Aviso "Encerrando X em 15 s" com "Cancelar"; sem resposta, encerra. Fora da emergência, só com confirmação no painel | Automático, só na emergência |

- Prioridade baixa e Efficiency mode também valem para CPU saturada. Eles mantêm o Windows e o Play responsivos, e o build continua usando a CPU ociosa.
- **Freio preventivo (rodada 1, ligado por padrão).** Compiladores e test runners sob o Play recebem prioridade abaixo do normal assim que surgem, antes de qualquer pressão. Os filhos criados depois herdam essa prioridade. O Efficiency mode continua só sob pressão. Dá para desligar nas configurações.
- **Definições do degrau 3 (rodada 1).** Órfão: processo cujo pai já morreu (conferido pelo horário de criação), com executável numa lista de ferramentas de dev e cwd ou comando sob `C:\dev`, ocioso há mais de N minutos. Esquecido: dev server (vite, next, node com porta aberta) cuja árvore não tem mais terminal vivo do Play, há mais de N minutos. Duplicado: mesmo executável, mesmo comando e mesmo cwd rodando mais de uma vez; o alvo é a cópia mais antiga e ociosa. Builds do Cargo no mesmo target não contam, porque o Cargo já os serializa. Toda morte automática vai para o log com o motivo.
- **Emergência (rodada 1, nota do dono no F3).** Entra com memória ≥ 95% sustentada, ou com a escada esgotada e a memória ainda subindo acima de 90%. A árvore culpada é a que mais usa ou mais cresce em memória, fora da lista "nunca tocar". As CLIs de agente não são encerradas: o alvo é o trabalho sob elas (cargo, node, test runners). Para CPU em emergência, o app aplica primeiro um teto de CPU por job object (Opção B como complemento) e só encerra um processo descontrolado (por exemplo, 100% de um núcleo por muito tempo sem progresso) indicado pela regra ou pela IA.
- **Avisar a sessão de origem.** Quando encerra ou pausa trabalho de um agente, o app avisa a sessão do harness que o iniciou: o que foi encerrado, por quê e o que fazer (por exemplo, repetir com menos paralelismo ou esperar). O mecanismo é a pergunta 15.
- `EmptyWorkingSet` (trim) não entra como alívio de memória: só empurra páginas para fora da RAM e o processo as puxa de volta. Pode entrar apenas como ação de diagnóstico, se o @product quiser.
- Toda ação tem motivo registrado (métrica, limiar e árvore) e resultado (memória e CPU antes e depois).
- **Estado das ações sobrevive a quedas.** O app grava em disco cada processo que pausou ou freou. Ao iniciar, depois de uma queda, de um reinício ou de uma atualização do Windows, retoma tudo o que ainda estiver pausado e devolve as prioridades. Ao sair normalmente, desfaz os freios. Sem isso, um processo pausado ficaria suspenso para sempre se o Clean Dev parasse no meio da pausa.

### Tema 4: Notificação em tempo real e desfazer
- Bandeja com estados de pressão, combinados com o estado do disco que já existe na `c-drive-space-guard`.
- Notificação do Windows por episódio: o que cruzou o limite, qual árvore pesa mais e a ação tomada, com os botões "Desfazer" e "Ver detalhes".
- Aba nova "Saúde" na navegação (rodada 1), com gráfico curto de memória e CPU, lista de árvores de trabalho, ações manuais (frear, pausar, retomar, encerrar com confirmação, marcar "nunca tocar"), modo ausente e relatório da ausência. O Painel do C: ganha uma faixa compacta de pressão (estado de memória e CPU) que leva à aba.
- Na emergência com o dono presente, a notificação tem contagem de 15 s e o botão "Cancelar".
- A notificação no celular durante a ausência fica para uma versão seguinte (rodada 1). No MVP, o relatório da ausência cobre a volta.
- Log de ações com o mesmo padrão de auditoria do histórico de limpezas.

### Tema 5: Modo ausente
- Ativação manual na bandeja ou na aba Saúde, com duração ("por 8 horas") ou "até eu voltar". Fim (rodada 1): ao fim da duração ou manualmente. Quando o app detecta teclado ou mouse, abre o relatório da ausência e pergunta se desliga. Se o Windows reiniciar, o modo continua até o fim da duração.
- Processos: degraus 1 a 3 automáticos; degrau 4 automático só na emergência (R-01 revisado).
- Disco: no modo ausente vale a mesma limpeza automática do regenerável do Tema 8, que roda nos dois modos.
- Relatório da ausência ao voltar: linha do tempo de picos, ações, espaço liberado e pendências que esperam o dono.
- Indicação clara de que o modo está ligado (ícone e texto), para o dono não esquecer o modo agressivo ativo.

### Tema 6: IA conselheira (R-03)
- Entrada: retrato com metadados das árvores (nome, comando com segredos removidos, cwd, RAM, CPU, idade, crescimento), métricas do sistema, modo atual e ações já tomadas no episódio.
- Saída: JSON validado por schema com ações da lista fechada (frear, pausar um trabalho para outro terminar, retomar, encerrar órfão pelo PID, encerrar a árvore culpada na emergência, não fazer nada, sugerir mudança de configuração) e uma explicação em pt-BR, que também vai no aviso à sessão de origem.
- Limite de autoridade: o app valida cada ação contra a tabela do Tema 3, o modo atual e a lista "nunca tocar", e executa sem pedir permissão o que passar. A IA não executa nada sozinha e só indica o degrau 4 quando a regra já declarou a emergência. Uma resposta inválida ou fora da lista é descartada.
- A IA também custa memória: cada `claude.exe` medido usa 0,3 a 0,7 GB. Momento (rodada 1): uma chamada por episódio, nos dois modos, quando o crítico persiste depois do freio e a memória está abaixo de ~95%. Acima disso, só as regras decidem. Reaproveita o seletor e o fallback de provedor da `c-drive-space-guard` (Claude Code → Codex → só regras).

### Tema 7: Encaixe no Clean Dev atual
- Reaproveita a bandeja, as configurações, o revisor por IA, o executor de limpeza e o log da `c-drive-space-guard`. Depende de ela terminar.
- Novo módulo no núcleo para ler processos e memória e para aplicar prioridade, EcoQoS, suspensão e encerramento (APIs Win32), sem elevação no dia a dia (mesma regra F11).
- Novas telas: aba "Saúde" (memória, CPU, árvores, modo ausente e relatório da ausência) e a faixa de pressão no Painel. A identidade visual é a do app, reusada com escopo de projeto (rodada 1): `src/lib/styles/tokens.css` e o `identity.md` da `c-drive-space-guard`. O protótipo e o manifesto são próprios deste briefing.

### Tema 8: Limpeza automática do regenerável (R-02 ampliado)
- Opção das configurações, ligada por padrão, válida nos modos presente e ausente.
- Ao cruzar o aviso de disco (~15 GB livres), o app apaga sozinho só candidatos da categoria **regenerável** do catálogo da `c-drive-space-guard`. Ficam de fora itens de projetos com processo do Play rodando (cwd), itens protegidos e itens incertos, que continuam na fila de revisão com confirmação.
- Valem as mesmas revalidações antes de executar (F4 da `c-drive-space-guard`), o mesmo log e uma notificação com o espaço liberado.
- A limpeza espera a pressão de memória e CPU voltar ao normal antes de começar, a menos que o disco esteja no crítico (5 GB). Nesse caso, roda com I/O em baixa prioridade.
- Quando a ferramenta tem comando oficial de limpeza (por exemplo, `pnpm store prune`), ele é preferido, como no catálogo.

## Risks

1. **Pausar ou encerrar quebra a implementação** (valor/viabilidade). Um comando pausado parece travado para o harness. O Bash do Claude Code tem timeout por comando, então pausar um `cargo build` por minutos pode fazer o agente cancelar ou falhar o passo. Encerrar um "órfão" que não era órfão mata trabalho vivo. Mitigação: pausa só para serializar trabalhos concorrentes, com teto e retomada automática; encerramento de trabalho ativo só na emergência, com aviso à sessão de origem; definições conservadoras de órfão (Tema 3) e "nunca tocar" com padrões. Testar o efeito real no spike (pergunta 4).
2. **Atribuição errada por PID reutilizado** (segurança). No Windows o PID do pai pode ser reaproveitado por outro processo. Mitigação: conferir o horário de criação do filho contra o do pai e exigir o padrão de comando ou cwd de dev para chamar algo de órfão.
3. **Memória tem pouco alívio sem perda** (viabilidade). Pesquisado: o trim não libera commit. Para memória sobram pausar e encerrar. Se o culpado estiver fora do Play (`vmmemWSL` com 6,1 GB, Chrome), o app não resolve. Mitigação: dizer com clareza quem está pesando, e não prometer o que não pode cumprir.
4. **O próprio guardião travar com a máquina** (viabilidade). Perto de 100% de memória, a WebView e a chamada de IA disputam RAM. Mitigação: reflexos inteiramente no núcleo Rust, sem alocar muito, com prioridade acima dos processos freados. A IA só entra fora do pior momento.
5. **Apagar sozinho no modo ausente** (segurança). Abre exceção à regra "nunca apagar sozinho". Apagar o `target` de um projeto que um agente vai compilar força uma recompilação inteira, que é cara em CPU e memória e aumenta a própria pressão que o app tenta aliviar. Mitigação: só regenerável (R-02), nunca em projeto com processo do Play rodando e revalidação antes de executar.
6. **Efficiency mode deixa os builds mais lentos** (usabilidade). O EcoQoS reduz frequência por design, e a implementação demora mais. Mitigação: o freio preventivo usa só prioridade abaixo do normal, sem EcoQoS; o Efficiency mode entra só sob pressão e é revertido sozinho quando ela some. Os dois ficam visíveis e o preventivo pode ser desligado.
7. **Fadiga de alertas** (usabilidade). CPU a 100% durante build é normal. Notificar a cada build faz o dono ignorar os avisos. Mitigação: janela contínua, histerese e uma notificação por episódio.
8. **Antivírus reagir à manipulação de processos** (viabilidade). O Kaspersky (`avp.exe`) está ativo. Suspender e encerrar processos de terceiros pode ser visto como comportamento suspeito. Testar no spike anterior ao @planner (pergunta 8).
9. **Segredos em linhas de comando** (privacidade). Argumentos podem levar tokens e URLs de banco com senha. Mitigação: remover segredos antes de mostrar ou de enviar à IA, e enviar só metadados.
10. **Notificação local não alcança quem saiu** (valor). No modo ausente, uma notificação do Windows ninguém vê. O "tomar providência" só acontece na volta. Aceito no MVP (rodada 1): o relatório da ausência cobre a volta e a notificação no celular fica para uma versão seguinte.
11. **Dependência da feature atual** (viabilidade). O modo ausente do disco precisa do catálogo, do executor e da revalidação da `c-drive-space-guard`. Se ela mudar na reta final, este escopo acompanha.
12. **Processo preso em pausa ou freio** (segurança). Se o Clean Dev cair, for fechado ou o Windows reiniciar durante uma pausa, o processo suspenso não volta sozinho e a implementação fica parada. Mitigação: registro em disco das ações ativas, retomada e restauração ao iniciar e ao sair, e pausa com duração máxima (Tema 3).
13. **A emergência encerra trabalho de um agente** (valor). Com o R-01 revisado, um build ou teste ativo pode ser encerrado. O passo do agente falha e ele precisa repetir, às vezes sem entender por quê. Mitigação: só na emergência declarada pela regra, alvo fora da lista "nunca tocar", aviso à sessão de origem com o motivo e a sugestão, e 15 s para cancelar com o dono presente. É o custo aceito pelo dono para o PC não travar.
14. **Limpeza automática com o dono presente** (segurança). Com o R-02 ampliado, o regenerável sai sem confirmação mesmo com o dono no PC, contrariando a regra da `c-drive-space-guard` para essa categoria. Apagar um cache que uma ferramenta está usando pode quebrar um comando em andamento, e não há desfazer para o que foi apagado. Mitigação: só regenerável, nunca em projeto com processo do Play rodando, revalidação antes de executar, comandos oficiais das ferramentas, log e notificação.

## Identified gaps

- **Sem linha de base de travamentos.** Ninguém mediu quantas vezes por semana a máquina trava nem quais processos estavam no pico. Estado desejado: zero travamentos por memória e zero implementações autônomas interrompidas por travamento ou disco. Hoje não há como medir o delta. O gravador de voo, aprovado para o MVP na rodada 1, fecha essa lacuna a partir da instalação.
- **Tempo de reação não definido.** É preciso um alvo (por exemplo, a primeira ação em até N segundos depois de cruzar 90%) e validar se a leitura periódica pega o pico a tempo. Picos de memória de um linker podem durar segundos.
- **Identidade das árvores.** O Play não expõe qual terminal ou agente é dono de cada processo. Só restam o comando e o cwd. Uma integração com o Play daria nomes melhores, mas o projeto é standalone (ver pergunta 10). Para avisar a sessão de origem (R-01 revisado), o app precisa achar essa sessão a partir da árvore (pergunta 15).
- **Autoridade visual de telas novas.** As telas novas ainda não têm protótipo. Rota decidida na rodada 1: reusar a identidade do app com escopo de projeto (`src/lib/styles/tokens.css` e o `identity.md` da `c-drive-space-guard`, tema tinta) num protótipo próprio deste briefing, construído pelo @refiner antes da aprovação.
- **Lista "nunca tocar".** Padrões decididos na rodada 1 (Tema 2). Falta a tela de edição nas configurações, que o @product especifica.
- **Spike antes do @planner (rodada 1).** Três comportamentos não foram testados nesta máquina: a espera do agente com um comando suspenso, a reação do Kaspersky e a persistência do EcoQoS aplicado de fora. O resultado vai para `researchs/` e decide os critérios dos degraus 1 e 2.

## Sources

Não houve leitura de arquivos em `plans/`. As evidências vêm da conversa, da medição somente leitura da máquina e de uma pesquisa curta na documentação da Microsoft.

- Conversa com o dono, 2026-12-04: mensagem de abertura do `@briefing` e as 4 decisões R-01 a R-04 (perguntas estruturadas).
- Rodada 1 de refinamento, 2026-12-04: decisões e notas do dono em `refinement-feedback.json` (F1 a F14) e duas respostas de esclarecimento na conversa do `@refiner` (emergência nos dois modos; limpeza do regenerável nos dois modos).
- Medições locais (somente leitura): `Win32_OperatingSystem`, `Win32_ComputerSystem`, `Win32_Processor`, `Win32_PageFileUsage`, `Get-Process` e a árvore de `Win32_Process` a partir de `aioson-play.exe`. Também `%USERPROFILE%\.wslconfig` e `.cargo/config.toml`.
- Código do Play (somente leitura): `C:\dev\aioson-play\src-tauri\src\process_util.rs` e `harness.rs` (encerramento com `taskkill /T`, sem job objects).
- Código atual do Clean Dev: `src-tauri/src/monitor/`, `src-tauri/Cargo.toml`.
- Feature irmã (somente leitura): `.aioson/briefings/c-drive-space-guard/briefings.md` (D-01, F4, F11, PROM-010) e `.aioson/context/prd-c-drive-space-guard.md` (`## Out of scope`).
- Pesquisa persistida: `researchs/windows-process-pressure-relief-2026/summary.md`. Páginas consultadas:
  - https://learn.microsoft.com/en-us/windows/win32/procthread/scheduling-priorities
  - https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-setprocessinformation
  - https://learn.microsoft.com/en-us/windows/win32/procthread/nested-jobs
  - https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_cpu_rate_control_information
  - https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-emptyworkingset
- Artefatos derivados: `solution-options.md` e `expansion-scout.md` (nesta pasta).

### Source Inventory

Briefing conversacional: não há arquivos em `plans/` para inventariar. As fontes não-arquivo estão listadas acima e são citadas diretamente no mapa de promessas: a conversa do `@briefing` (2026-12-04) e as respostas R-01 a R-04. A medição da máquina está transcrita em `## Context`.

| Source | Path | Type | Role | Fingerprint | Usage | Purpose |
|---|---|---|---|---|---|---|

### Source Promise Map

| PROM | Source | Locator | Approved intent | State |
|---|---|---|---|---|
| PROM-001 | conversa @briefing 2026-12-04 | "o app também monitorar isso, memoria sendo usada acima de 90%" | Monitorar a memória continuamente, com limite crítico padrão de 90% | required |
| PROM-002 | conversa @briefing 2026-12-04 | "para ele analisar e aliviar o uso da memoria dos processos que o play levantou" | Identificar os processos criados pelo Play e aliviar a memória deles | required |
| PROM-003 | conversa @briefing 2026-12-04 | "a mesma coisa com o processamento" | Monitorar a CPU e aliviar o processamento dos processos do Play | required |
| PROM-004 | conversa @briefing 2026-12-04 | "tanto compitação, testes, e uso essessivos de cores do processador" | Reconhecer compilação, testes e uso excessivo de núcleos como fontes de pressão | required |
| PROM-005 | conversa @briefing 2026-12-04 | "monitorando e notificando em tempo real para a gente tomar providencia" | Notificar em tempo real para o dono agir | required |
| PROM-006 | conversa @briefing 2026-12-04 | "deixar uma opção de ele auto atuar" | Modo opcional em que o app age sozinho enquanto o dono está ausente | required |
| PROM-007 | conversa @briefing 2026-12-04 | "liberar espaço apagando esses arquivos que não danifica o computador" | Apagar sem confirmação o que não causa dano, só a categoria regenerável. Por R-02 ampliado na rodada 1, nos dois modos | required |
| PROM-008 | conversa @briefing 2026-12-04 | "agir sozinho em tomar providencias com relação a diminuir o uso da memoria e processamento e deixar o PC saldável" | No modo ausente, reduzir memória e CPU sozinho. Por R-01 revisado na rodada 1, até encerrar o processo culpado na emergência | required |
| PROM-009 | conversa @briefing 2026-12-04 | "pode usar tanto o Claude code ou codex como harness para dar esta inteligencia" | Usar Claude Code ou Codex como inteligência. Por R-03, como conselheira com ações fechadas | required |
| PROM-010 | conversa @briefing 2026-12-04 | "evita de travar o computador ou ficar sem espaço e parar as implementações" | Resultado esperado: as implementações não param por travamento nem por falta de espaço | required |
| PROM-011 | conversa @briefing 2026-12-04 (resposta R-01) | "Nunca mata o build ou teste ativo de um agente" | Fora da emergência, encerrar trabalho ativo de agente nunca é automático. Revisado na rodada 1 (PROM-013): na emergência, o app encerra e avisa a sessão de origem | required |
| PROM-012 | conversa @briefing 2026-12-04 (resposta R-04) | "Freia na hora e avisa você, com a opção de desfazer" | No modo presente, ações sem perda são automáticas, com aviso e desfazer | required |
| PROM-013 | conversa @refiner 2026-12-04 (nota no F3) | "tem que encerrar os processos que estão trabando o computador ... e avisar a sessão que iniciou" | Na emergência, encerrar os processos que estão travando o computador e avisar a sessão do harness que os iniciou | required |
| PROM-014 | conversa @refiner 2026-12-04 (nota no F7) | "No caso de memoria entrar em 95% já crítico o windows já começa tomar providencias extremas ... seria interessante em 90% já" | Agir desde 90% de memória, porque a 95% o Windows já está em estado extremo | required |
| PROM-015 | conversa @refiner 2026-12-04 (nota no F7) | "o processador em 100% por muito tempo" | CPU a 100% por muito tempo dispara ação | required |
| PROM-016 | conversa @refiner 2026-12-04 (nota no F7) | "quem sabe super aquecimento" | Considerar o superaquecimento da CPU como sinal, se for medível sem driver (pergunta 16) | deferred |
| PROM-017 | conversa @refiner 2026-12-04 (nota no F7) | "caches que sempre são gerados automaticos que nunca são deletados que podem ser deletados sem pedir permissão" | Apagar sem pedir permissão caches e arquivos inúteis gerados automaticamente; pela resposta de esclarecimento, nos dois modos | required |
| PROM-018 | conversa @refiner 2026-12-04 (resposta de esclarecimento) | "Nos dois modos; presente com 15 s" | A emergência vale nos dois modos; com o dono presente, aviso com 15 s para cancelar | required |

## Open questions

1. [decision-required] **Resolvida na rodada 1 (F1).** O modo ausente termina ao fim da duração escolhida ou manualmente. Atividade de teclado ou mouse abre o relatório e pergunta se desliga. O modo sobrevive a um reinício do Windows até o fim da duração.
2. [testable] **O que é CPU "excessiva"?** Padrão da rodada 1: ≥ 90% por 60 s contínuos, com histerese de 5 pontos; emergência de CPU com 100% por vários minutos depois do freio. Validar com um `cargo build` real do `aioson-play` para não disparar em todo build.
3. [research-able] **Resolvida na rodada 1 (F10).** O crítico dispara com carga física ≥ 90% ou commit ≥ 90% do limite; atenção a partir de 80%; emergência a partir de 95%.
4. [testable] **A pausa para serializar trabalhos aguenta o tempo limite do agente?** No spike, suspender por 2 a 5 min um `cargo build` sob o Claude Code e sob o Codex. Se o agente abortar, a pausa automática sai do modo ausente (F2).
5. [research-able] **Definições de órfão, esquecido e duplicado:** resolvidas na rodada 1 (F9, Tema 3). Resta calibrar o N de minutos de ociosidade.
6. [decision-required] **Resolvida na rodada 1 (F10).** Processos fora do Play aparecem só como informação, com nome e memória.
7. [decision-required] **Resolvida na rodada 1 (F7).** Uma chamada de IA por episódio, nos dois modos, depois do freio e com a memória abaixo de ~95%.
8. [testable] **O Kaspersky bloqueia ou alerta** quando o Clean Dev muda a prioridade, aplica EcoQoS, suspende ou encerra processos de terceiros? Faz parte do spike (F11).
9. [decision-required] **Resolvida na rodada 1 (F4).** A notificação no celular fica para uma versão seguinte; o MVP entrega o relatório da ausência.
10. [out-of-scope] **Integração ampla com o Play** (pedir ao Play que pause a fila de agentes ou nomear árvores por feature) continua fora. O aviso à sessão de origem, pedido na rodada 1, fica na pergunta 15.
11. [testable] **Resolvida na rodada 1 (F10, nota no F7).** A limpeza automática do regenerável começa no aviso (~15 GB), nos dois modos (Tema 8).
12. [decision-required] **Prevenção global:** só guiar (padrão, coerente com o "fora de escopo" da `c-drive-space-guard`) ou aplicar sozinho limites globais (`CARGO_BUILD_JOBS`, workers do Playwright)? O freio preventivo da rodada 1 reduz a necessidade de limites fixos.
13. [decision-required] **Resolvida na rodada 1 (F5).** Play, Clean Dev, bancos e CLIs de agente vêm protegidos contra pausa e encerramento.
14. [decision-required] **Resolvida na rodada 1 (F6).** Freio preventivo ligado por padrão, com opção de desligar.
15. [research-able] **Como avisar a sessão que iniciou o processo encerrado?** O projeto é standalone e o Play não expõe qual sessão é dona de cada processo. Caminhos possíveis: (a) hooks do Claude Code e do Codex, instalados pelo Clean Dev nos projetos, que leem um evento do app e injetam o aviso no contexto do agente; (b) um canal do Play que repassa a mensagem à sessão; (c) um arquivo de aviso no projeto, somado à falha visível do comando. Afeta a PROM-013.
16. [research-able] **Dá para ler a temperatura da CPU sem driver nem elevação?** No Ryzen, leituras confiáveis costumam exigir um driver de kernel, que o antivírus pode bloquear. Se não der, o superaquecimento fica fora (PROM-016).

### Resolvidas nesta sessão (2026-12-04)

- R-01 Autoridade no modo ausente: frear, pausar e encerrar órfãos, esquecidos e duplicados. Revisado na rodada 1: na emergência, também o processo culpado, com aviso à sessão de origem.
- R-02 Disco: só o regenerável é apagado sem confirmação. Ampliado na rodada 1: nos dois modos, ligado por padrão. É uma exceção à PROM-010 da `c-drive-space-guard` só para essa categoria.
- R-03 IA: regras agem e a IA aconselha com lista fechada, validada e executada pelo app sem pedir permissão.
- R-04 Modo presente: prioridade baixa e Efficiency mode automáticos, com aviso e desfazer. Pausar e encerrar pedem confirmação, exceto a emergência, que encerra após 15 s sem resposta.

### Revisões da rodada 1 de refinamento (2026-12-04)

- Nota no F3 e resposta seguinte: na emergência, o app encerra o processo culpado e avisa a sessão de origem, nos dois modos; com o dono presente, há 15 s para cancelar.
- Nota no F7 e resposta seguinte: a limpeza automática do regenerável vale nos dois modos, ligada por padrão; o app age desde 90% de memória e trata 95% como emergência; CPU a 100% por muito tempo dispara ação; o superaquecimento entra se for medível.

## Additional files

- `solution-options.md`: cinco formatos de solução comparados, com a Opção A recomendada.
- `expansion-scout.md`: possibilidades, mapa de superfície operacional e perguntas para o @refiner.
