---
feature: resource-pressure-guard
classification: MEDIUM
feature_completeness: required
product_scope: approved
prd_ready: approved
sheldon_review: approved
prototype: .aioson/briefings/resource-pressure-guard/prototype.html
prototype_status: current
prototype_feature: resource-pressure-guard
identity: .aioson/context/identity.md
identity_status: project
---

# PRD: Guardião de memória e CPU com modo ausente (Clean Dev)

## Vision

O Clean Dev passa a vigiar a memória e a CPU enquanto o AIOSON Play roda agentes que compilam e testam. A partir de 90% de memória, ou com a CPU saturada por um minuto, o app acha o trabalho do Play responsável ("cargo build em aioson-play, da sessão do Claude") e sobe uma escada de alívio:
1. freia;
2. pausa um trabalho para o outro terminar;
3. encerra órfãos e esquecidos;
4. na emergência, encerra o culpado e avisa a sessão do agente.

Cada passo mostra o alvo, o motivo e, quando dá, o desfazer. O modo ausente age sem perguntar e deixa um relatório para a volta. Nos dois modos, o regenerável do disco sai sozinho. Assim a máquina não trava e as implementações não param por memória nem por espaço.

## Problem and users

**Usuário:** o dono, único usuário. É desenvolvedor no Windows 11 (16 threads, 31,9 GB de RAM), roda vários agentes Claude Code e Codex no AIOSON Play e muitas vezes deixa o PC implementando sozinho.

**Situação que dispara:** dois ou mais agentes compilam e testam ao mesmo tempo. A memória chega perto de 100%, o Windows pagina sem parar e congela. Com o dono fora, ninguém reage, e uma implementação de horas para no meio.

**Paliativo atual:** limites fixos (`jobs = 4` no Cargo, `memory=6GB` no WSL), que subutilizam a máquina e não cobrem `node` nem vários agentes; o Gerenciador de Tarefas mostra "node ×11" sem o projeto (71 processos sob o Play em 2026-12-04).

**Custo de não agir:** implementações perdidas, reinícios forçados com risco de corromper dados e a obrigação de vigiar a máquina.

### Formas comparadas antes de fechar o escopo

- **Limites fixos** (hoje) e **só notificar** falham com o dono fora (PROM-006, PROM-008).
- **A: regras + IA conselheira + modo ausente (escolhida):** age em segundos, sem depender da IA nem do Play (R-01 a R-04, F1 a F14).
- **B (job object)** entra só como o teto da emergência de CPU, e **C (fila)** só como o degrau 2. Por inteiro, B repetiria os limites fixos e C exigiria integração com o Play.

## Feature Capability Map

| CAP | Promised outcome | Actor / trigger | Scope decision | Rationale |
|---|---|---|---|---|
| CAP-pressure-monitor | Memória física, commit e CPU lidos a cada 2 s, mesmo com a janela fechada, e classificados em normal, atenção, crítico ou emergência | Núcleo do app, sempre ligado | required | PROM-001, PROM-003, PROM-014, PROM-015; F7, F10 |
| CAP-play-trees | Processos do Play em árvores que o dono reconhece (comando · projeto · sessão), com órfãos, esquecidos e duplicados; fora do Play só como informação | Núcleo do app; dono na Saúde | required | PROM-002, PROM-004; F9, F10 |
| CAP-relief-ladder | Degraus 1 a 3 com autoridade por modo, motivo, registro e desfazer; freio preventivo e "nunca tocar"; recuperação depois de quedas | Núcleo do app no crítico; dono em ações manuais | required | PROM-002, PROM-003, PROM-008, PROM-011, PROM-012; F2, F5, F6, F9 |
| CAP-emergency | Na emergência de memória ou CPU, a árvore culpada é encerrada: com o dono presente, depois de 15 s sem "Cancelar"; no modo ausente, na hora | Núcleo do app ao declarar a emergência | required | PROM-010, PROM-011, PROM-013, PROM-014, PROM-015, PROM-018; F3 |
| CAP-session-notice | A sessão de origem recebe no próximo comando o que foi encerrado ou pausado, por quê e o que fazer; sem entrega, o aviso fica no app | Núcleo do app; dono instala o aviso | required | PROM-013; pergunta 15 |
| CAP-pressure-alerts | Notificação por episódio, bandeja com o pior estado entre disco e pressão e faixa de pressão no Painel | Núcleo do app em cada mudança de estado | required | PROM-005; F12 |
| CAP-health-tab | Aba "Saúde" com régua, gravador de 10 min, escada, árvores com detalhe e ações manuais, e fora do Play | Dono abre a Saúde | required | PROM-001, PROM-005; F12 |
| CAP-away-mode | Modo ausente por 2, 4 ou 8 h ou até voltar; age sozinho dentro dos limites, sobrevive a reinício e entrega o relatório da ausência | Dono em "Estou saindo…"; volta detectada | required | PROM-006, PROM-008, PROM-010; F1, F4 |
| CAP-ai-advisor | Claude Code ou Codex escolhe ações de uma lista fechada a partir de um retrato só de metadados; o app valida e executa ou propõe | Núcleo do app, uma vez por episódio | required | PROM-009; R-03, F7 |
| CAP-auto-clean | No aviso de disco, nos dois modos, o regenerável que nada está usando sai sem confirmação, e o Painel mostra a última limpeza automática | Núcleo do app no cruzamento do aviso | required | PROM-007, PROM-010, PROM-017; R-02, F14 |
| CAP-flight-recorder | Últimos 10 min de amostras em disco e o que subiu antes de uma parada inesperada | Núcleo do app; dono depois de um reinício | required | PROM-010; F8 |
| CAP-pressure-settings | Limiares, CPU, pausa, interruptores, "nunca tocar" e aviso às sessões, com máscara e validação | Dono em Configurações de pressão | required | PROM-001, PROM-014; F5, F6, F10 |

## Source Coverage

| Promise | Product decision | CAP / AC | Evidence / rationale |
|---|---|---|---|
| PROM-001 | required | CAP-pressure-monitor, CAP-health-tab, CAP-pressure-settings / AC-PG-01, AC-PG-02, AC-PG-32, AC-PG-50 | Leitura contínua com crítico padrão de 90%, configurável. |
| PROM-002 | required | CAP-play-trees, CAP-relief-ladder / AC-PG-05, AC-PG-06, AC-PG-11, AC-PG-13, AC-PG-14 | Árvores de trabalho do Play aliviadas pela escada. |
| PROM-003 | required | CAP-pressure-monitor, CAP-relief-ladder, CAP-emergency / AC-PG-03, AC-PG-10, AC-PG-11, AC-PG-25 | Janela contínua de CPU; freio, Efficiency mode e teto de CPU. |
| PROM-004 | required | CAP-play-trees, CAP-relief-ladder / AC-PG-05, AC-PG-07, AC-PG-10 | Compiladores e test runners reconhecidos pelo comando. |
| PROM-005 | required | CAP-pressure-alerts, CAP-health-tab / AC-PG-29, AC-PG-30, AC-PG-31, AC-PG-32, AC-PG-55 | Notificação por episódio, bandeja e faixa no Painel (F12). |
| PROM-006 | required | CAP-away-mode / AC-PG-35, AC-PG-36, AC-PG-37, AC-PG-38 | Modo ligado pelo dono, com fim pela duração ou manual (F1). |
| PROM-007 | required | CAP-auto-clean / AC-PG-44, AC-PG-45, AC-PG-46, AC-PG-47, AC-PG-54 | Só o regenerável, nos dois modos (R-02 ampliado). |
| PROM-008 | required | CAP-away-mode, CAP-relief-ladder, CAP-emergency / AC-PG-13, AC-PG-14, AC-PG-23, AC-PG-36 | Degraus 1 a 3 automáticos e o 4 na emergência (R-01 revisado). |
| PROM-009 | required | CAP-ai-advisor / AC-PG-40, AC-PG-41, AC-PG-42, AC-PG-43 | Claude Code → Codex → só regras, com lista fechada (R-03). |
| PROM-010 | required | CAP-emergency, CAP-auto-clean, CAP-flight-recorder, CAP-away-mode / AC-PG-20, AC-PG-39, AC-PG-44, AC-PG-48, AC-PG-49 | Emergência contra travamento, limpeza contra disco cheio; gravador e relatório medem (Success metrics). |
| PROM-011 | required | CAP-relief-ladder, CAP-emergency / AC-PG-16, AC-PG-20 | Fora da emergência, encerrar trabalho ativo só manualmente, com modal; na emergência vale a PROM-013. |
| PROM-012 | required | CAP-relief-ladder / AC-PG-11, AC-PG-12 | Freio automático com aviso e "Desfazer" (R-04). |
| PROM-013 | required | CAP-emergency, CAP-session-notice / AC-PG-20, AC-PG-26, AC-PG-27, AC-PG-28 | Hooks de usuário do Claude Code e do Codex (`researchs/agent-session-notice-hooks-2026/summary.md`). |
| PROM-014 | required | CAP-pressure-monitor, CAP-relief-ladder / AC-PG-02, AC-PG-11 | Age desde 90%; 95% sustentado é emergência (nota no F7). |
| PROM-015 | required | CAP-pressure-monitor, CAP-emergency / AC-PG-03, AC-PG-25 | ≥ 90% por 60 s satura; ≥ 98% por 5 min depois do freio é emergência. |
| PROM-016 | deferred | — | `deferred` no briefing aprovado pelo usuário (`briefing:approve`, 2026-12-04): a temperatura do Ryzen costuma exigir driver de kernel; volta com a pergunta 16. |
| PROM-017 | required | CAP-auto-clean, CAP-pressure-settings / AC-PG-44, AC-PG-46, AC-PG-51 | Sem pedir permissão, nos dois modos, ligado por padrão. |
| PROM-018 | required | CAP-emergency / AC-PG-21, AC-PG-22, AC-PG-23 | Nos dois modos; 15 s para cancelar com o dono presente. |

### Decisões aprovadas da revisão (rodada 1)

Autoridade verificada: relatório `applied`/`binding`; `refinement-feedback.applied-round1.json` com slug, `round: 1` e `source_hash` `6921c605…` iguais; `applied_hash` `a39c4ede…` igual ao `approved_sha256`; 14 decisões `accepted` com seleções válidas.

Rastreio: F1 `away-duration-or-return` → AC-PG-35, AC-PG-37, AC-PG-38 · F2 `pause-to-let-other-finish` → AC-PG-13 · F3 `emergency-kill-newest` com a nota do dono e o esclarecimento (alvo é a árvore culpada, não a mais nova) → AC-PG-20 a AC-PG-24 · F4 `report-now-remote-later` → AC-PG-39; celular fora do escopo · F5 `protect-play-dbs-agents` → AC-PG-15, AC-PG-52 · F6 `preventive-on` → AC-PG-10, AC-PG-51 · F7 `ai-after-reflexes-below-95` com a nota do dono → AC-PG-02, AC-PG-03, AC-PG-40 · F8 `flight-recorder-mvp` → AC-PG-48, AC-PG-49 · F9 definições do degrau 3 → AC-PG-07 · F10 padrões → AC-PG-02, AC-PG-03, AC-PG-08, AC-PG-44 · F11 spike → pergunta aberta 1 · F12 `health-tab-plus-home-strip` → AC-PG-31, AC-PG-32 · F13 identidade do app com escopo de projeto → "Visual identity" · F14 limpeza espera a pressão passar → AC-PG-46.

## Current System Fit

Inspeção do repositório em 2026-12-04. O app da `c-drive-space-guard` está em implementação em outra sessão, e esta feature não edita os artefatos dela. O `src-tauri/Cargo.toml` não tem nenhuma crate que leia processos, memória ou CPU.

| CAP | Existing behavior / evidence | Fit decision | Required product delta |
|---|---|---|---|
| CAP-pressure-monitor | `src-tauri/src/monitor/mod.rs` (`spawn_loop`) lê só o espaço do `C:` a cada `read_interval_secs` (60 s, `src-tauri/src/settings/store.rs`); `src-tauri/src/monitor/crossing.rs` classifica o disco | extend | Leitura de memória, commit e CPU a cada 2 s no mesmo núcleo, com os estados de pressão |
| CAP-play-trees | Nenhuma enumeração de processos; `src-tauri/src/scan/project.rs` reconhece projetos por pasta e atividade, sem ver processos | new | Árvores de trabalho, sessão de origem, órfãos, esquecidos, duplicados e fora do Play |
| CAP-relief-ladder | Nenhuma ação sobre processos; `src-tauri/src/batch/journal.rs` grava o diário antes de cada passo, padrão reaproveitável | new | Degraus 1 a 3, freio preventivo, desfazer, "nunca tocar" e diário de pausas, freios e tetos |
| CAP-emergency | O único fluxo destrutivo é o lote confirmado (`src-tauri/src/batch/executor.rs`) | new | Emergência de memória e CPU, culpado, contagem de 15 s, conferência e limites |
| CAP-session-notice | `src-tauri/src/ai/provider.rs` (`find_executable`) acha `claude` e `codex`; nada escreve na configuração das CLIs | new | Instalar e remover os hooks com confirmação, entregar só à sessão de origem e mostrar o estado |
| CAP-pressure-alerts | `src-tauri/src/monitor/notify.rs` (notificação do crítico de disco), `src-tauri/src/monitor/tray.rs` e `src/routes/tray/+page.svelte` (estado do disco), `src/routes/+page.svelte` (Painel) | extend | Notificações por episódio, pior estado na bandeja, modo ausente no popover e faixa no Painel |
| CAP-health-tab | `src/lib/components/AppNav.svelte` lista Painel, Revisão, Docker, Quarentena e Histórico; não há tela de processos | extend | "Saúde" na navegação e a tela nova |
| CAP-away-mode | Nenhum modo autônomo; `src-tauri/src/settings/store.rs` só guarda `start_with_windows`, e nada em `src-tauri/src` registra o app no início do Windows (AC-49 pendente da feature irmã) | new | Modo ausente persistido, volta detectada, relatório e retorno após o logon |
| CAP-ai-advisor | `src-tauri/src/ai/provider.rs` chama `claude -p --no-session-persistence --json-schema` e `codex exec --ephemeral --sandbox read-only --output-schema`, com fallback, timeout e cancelamento | extend | Retrato de pressão, schema de ações fechadas, validador e uma chamada por episódio |
| CAP-auto-clean | `src-tauri/src/scan/mod.rs` (`apply_protection`) pré-marca o regenerável, inclusive o que a IA rebaixou a incerto. `src-tauri/src/batch/mod.rs` só cria lote por `BatchProposal::confirm`, e o AC-24 da feature irmã proíbe o monitor de apagar. `src-tauri/src/batch/revalidate.rs` revalida e `src-tauri/src/history.rs` grava o Histórico. `src-tauri/src/monitor/notify.rs`, `src/routes/settings/+page.svelte` e `src/routes/review/+page.svelte` prometem que nada sai sem confirmação | extend | Lote automático próprio, ligado pela opção, com a seleção da RULE-06, a mesma revalidação e a marca "automático" no Histórico; troca dos textos (AC-PG-54); o lote confirmado não muda |
| CAP-flight-recorder | `src-tauri/src/history.rs` (`ReadingLog`) registra leituras espaçadas do disco, sem memória, CPU nem janela rolante | new | Gravação dos últimos 10 min e "Antes da última parada" |
| CAP-pressure-settings | `src-tauri/src/settings/store.rs`, `src-tauri/src/settings/validate.rs`, `src/lib/settings-validation.ts` e `src/routes/settings/+page.svelte` guardam e validam disco e IA | extend | Seção própria de pressão com as mesmas regras de máscara e validação |

## MVP scope

Entram as 12 capacidades do Capability Map, com estas definições, padrões e escada.

### Definições

- **Memória:** o maior valor entre a carga física e o commit em relação ao limite.
- **Estados e saídas** (histerese de 5 pontos):

| Estado | Entra | Sai |
|---|---|---|
| Atenção | memória ≥ 80% | memória < 75% |
| Crítico | memória ≥ 90% | memória < 85% |
| Emergência de memória | memória ≥ 95% por 10 s, ou escada esgotada com a memória subindo ≥ 1 ponto em 30 s acima do crítico | memória < 90% |
| CPU saturada | CPU total ≥ 90% por 60 s | CPU < 85% por 60 s |
| Emergência de CPU | CPU ≥ 98% por 5 min com o freio aplicado | CPU < 85% por 60 s |

- **Episódio:** começa quando a memória entra no crítico ou a CPU satura, e termina depois de 60 s com as duas abaixo desses níveis. "Uma vez por episódio" vale para a notificação de início, a chamada da IA e a nova tentativa de uma ação recusada.
- **Árvore de trabalho:** um processo de trabalho e os seus descendentes.
  - O processo de trabalho é o primeiro abaixo de um terminal do Play ou de uma CLI de agente que não é shell (`cmd`, `powershell`, `pwsh`, `bash`, `sh`, `conhost`) nem CLI de agente.
  - Cada CLI de agente aparece como uma árvore só dela.
  - É do Play o que descende do `aioson-play.exe`, conferido pelo horário de criação.
- **Trabalho pesado:** árvore com compilador ou test runner usando ≥ 1 GB.
- **Órfão do Play:** um processo com todas estas condições:
  - o app já o viu como descendente do Play (PID e horário de criação);
  - o pai dele morreu;
  - o executável é de ferramenta de dev e o cwd ou o comando fica sob `C:\dev`;
  - está ocioso há mais de 30 min.

  Um processo de pai morto que o app nunca viu no Play fica em "Fora do Play".
- **Esquecido:** dev server com porta aberta cuja árvore não tem terminal vivo do Play há mais de 30 min. O servidor de preview que o `.aioson/preview.json` do projeto declara rodando nunca é esquecido.
- **Duplicado:** mesmo executável, comando e cwd mais de uma vez. O alvo é a cópia mais antiga e ociosa, e builds do Cargo no mesmo target não contam.
- **Escada esgotada:** cada degrau permitido no modo atual já agiu ou não tem alvo. Uma proposta esperando confirmação não conta.
- **Culpado da emergência de memória:** entre os trabalhos pesados fora do "nunca tocar", o que mais cresceu nos últimos 60 s. Com empate ou sem crescimento, o que usa mais memória. Sem trabalho pesado no Play, não há culpado.
- **Processo descontrolado:** processo da árvore com teto de CPU que não é compilador, linker nem test runner reconhecido e que ocupa sozinho um thread lógico inteiro há ≥ 10 min sem ler nem gravar em disco.

### Padrões

- **Configuráveis:** atenção 80%, crítico 90%, emergência 95%, CPU saturada 90% por 60 s e pausa máxima de 5 min.
- **Fixos no MVP:**
  - leitura a cada 2 s, histerese de 5 pontos e ociosidade de 30 min;
  - a emergência de CPU e o teto de 50% da CPU;
  - 15 s de contagem e rearme 2 min depois de "Cancelar";
  - 30 s de espera depois de um encerramento e no máximo 3 encerramentos de emergência por episódio.

### Escada de alívio e autoridade por modo (Tema 3)

| Degrau | Ação | Reversível | Dono presente | Modo ausente |
|---|---|---|---|---|
| 1 | Prioridade abaixo do normal + Efficiency mode: na árvore com mais memória (crítico) ou mais CPU (CPU saturada) | Sim: sozinho depois de 60 s fora da pressão, ou pelo "Desfazer" | Automático + notificação | Automático |
| 2 | Com 2 ou mais trabalhos pesados, pausar o mais novo até o outro terminar, até a memória cair abaixo da atenção ou até o teto | Sim | Pede confirmação | Automático, salvo o BR-01 |
| 3 | Encerrar órfãos, esquecidos e duplicados | Não | Pede confirmação | Automático |
| 4 | Emergência: encerrar o culpado e avisar a sessão de origem | Não | Aviso de 15 s com "Cancelar"; sem resposta, encerra | Automático, na hora |

- Os degraus 2 e 3 só agem com memória crítica ou CPU saturada.
- Uma árvore já pausada e retomada não é pausada de novo no mesmo episódio.
- Desfeito o freio, compiladores e test runners voltam ao freio preventivo quando ele está ligado; o resto volta à prioridade normal.
- Antes de encerrar, o app confere de novo que a emergência continua e que o alvo é o mesmo processo (PID e horário de criação). Se algo mudou, não encerra e registra o motivo.
- Depois de um encerramento, o app espera 30 s antes de outra emergência. Depois de 3 no episódio, para de encerrar e avisa.
- Na emergência de CPU, o teto vem antes de encerrar um processo descontrolado.
- O aviso à sessão de origem (pergunta 15, resolvida aqui) usa hooks de usuário do Claude Code e do Codex, instalados pelo dono com confirmação.

## Out of scope

- Notificação no celular durante a ausência: versão seguinte (F4).
- Temperatura da CPU (PROM-016, pergunta 16): adiada.
- Guia ou aplicação de limites globais e permanentes (`CARGO_BUILD_JOBS`, workers do Playwright, `.wslconfig`; pergunta 12): fora do MVP, porque o freio preventivo cobre o caso principal sem mexer em outras ferramentas. A sugestão da IA para um episódio (AC-PG-42) continua.
- Integração com o Play para pausar a fila de agentes ou nomear árvores por feature (pergunta 10): o projeto é standalone.
- Agir em processos fora do Play (`vmmemWSL`/Docker, Chrome, VS Code, antivírus).
- Trim do working set (não libera commit).
- Elevação (UAC) para ações de pressão (F11 da `c-drive-space-guard`).
- Remover ou editar os itens embutidos do "nunca tocar".
- Configurar na interface os padrões marcados como fixos em "MVP scope".
- Histórico dos episódios do modo presente (ficam a Saúde, o relatório e o log).
- OBS-344c61, OBS-35a430 e OBS-9aafe2: são da `c-drive-space-guard`.

## User flows

1. **Episódio com o dono presente.**
   - Com `cargo build` e `playwright test` rodando, a memória chega a 91%. Em até 2 leituras, o app freia o cargo build.
   - A bandeja e o Painel passam a crítico, e a notificação "Memória em 91%. Freei cargo build em aioson-play" traz "Desfazer" e "Ver detalhes".
   - Se o crítico persiste, a Saúde propõe "Pausar playwright test…" num modal com a consequência.
   - Sucesso: a memória cai e o freio sai sozinho.
   - Falha visível: uma ação recusada aparece com o motivo.
2. **Emergência com o dono presente.**
   - Com 95% por 10 s, aparece "Encerrando playwright test em clean-dev em 15 s", com "Cancelar" e "Encerrar agora".
   - Sem resposta e com a emergência confirmada aos 15 s, o app encerra. A Saúde mostra "Pressão aliviada.", e a sessão de origem recebe o aviso no próximo comando.
   - Com "Cancelar", o app arma de novo em 2 min se a emergência continuar.
3. **Noite fora.**
   - "Estou saindo…" com 8 h liga a faixa "Modo ausente até 07:30".
   - O app freia, pausa, encerra esquecidos e, na emergência, o culpado. No aviso de disco, apaga o regenerável depois que a pressão passa.
   - Na volta, o mouse abre "Enquanto você estava fora". Sem ações, o relatório diz "Nada aconteceu enquanto você estava fora."
4. **Aviso às sessões.**
   - "Instalar" abre o modal que nomeia o arquivo. Depois, o estado passa a "instalado", e o Codex pede para confiar no hook em `/hooks`.
   - Com o arquivo ilegível, nada muda e o motivo aparece.
5. **Ajustar a pressão.**
   - Um crítico igual à emergência mostra o erro ao lado do campo, e "Salvar" mostra "Corrija os campos marcados.".
   - Corrigido, aparece "Configurações salvas.".
6. **Play fechado ou leitura com erro.**
   - Sem o Play, a Saúde mostra "O Play não está aberto.".
   - Se a leitura dos processos falha, a Saúde mostra "Não deu para ler os processos.", continua medindo memória e CPU e para a escada.

## Success metrics

Metas propostas; a linha de base começa com o gravador de voo.

| Métrica | Meta | Como medir | Janela |
|---|---|---|---|
| Travamentos por memória com o app ligado | 0 | Gravador e relatório: nenhuma parada com memória ≥ 95% nos 10 min antes | 2 primeiras semanas |
| Implementações autônomas paradas por travamento ou disco cheio | 0 | Relatórios de ausência e log de auditoria | 2 primeiras semanas |
| Tempo até a primeira ação após o crítico | ≤ 2 leituras (~4 s) | Log de auditoria | Contínuo |
| Falso alarme de CPU num build normal | 0 num `cargo build` do aioson-play | Spike (pergunta 2) | Uma medição |
| Custo do monitor | < 1% de CPU | Medição de 10 min (AC-PG-04) | Por release |

## Prototype contract

- status: current
- feature: resource-pressure-guard
- prototype: .aioson/briefings/resource-pressure-guard/prototype.html
- manifest: .aioson/briefings/resource-pressure-guard/prototype-manifest.md
- identity: .aioson/context/identity.md
- binding interactions: `freio-desfazer`, `freio-manual`, `pausa-confirmar`, `orfaos-encerrar`, `emergencia-contagem`, `emergencia-cancelar`, `arvore-detalhe`, `protegido-bloqueado`, `nunca-tocar`, `ausente-ligar`, `ausente-volta`, `ausente-desligar`, `relatorio-ausencia`, `config-validar`, `config-switches`, `painel-faixa`, `bandeja-popover`
- binding states: os da matriz de runtime do manifesto, incluindo os widgets do Painel (AC-PG-31, AC-PG-55).
- approved deviations:
  1. **Configurações de pressão numa seção própria**, aberta de Configurações e da Saúde, com o layout do protótipo.
  2. **Seção nova "Aviso às sessões dos agentes".** A pergunta 15 foi resolvida depois do protótipo.
  3. **Estado real do aviso à sessão.** "entrega a definir (pergunta 15 do briefing)" vira "aguardando…", "entregue…" ou "não entregue" (AC-PG-28). As referências a PROM saem do texto do app.
  4. **Partes que ficam só no protótipo (deferred, fora do app):** `cenario-simulado` (o seletor "simulação" e "Simular sua volta") e `tour` (5 passos e o botão "?"). O app usa leituras e detecção de teclado e mouse reais. O tour explica o mock a quem revisa e cita PROM-*.
  5. **Histórico com lotes automáticos.** O Histórico, fora do protótipo, marca o lote da limpeza automática como "automático".
  6. **Só desktop.** O layout de celular não é requisito.
  7. **Confirmação ao tirar proteção.** O protótipo remove do "nunca tocar" sem modal. A regra `status-change-confirmation` e o padrão de `src/lib/components/ProtectedPathsSection.svelte` pedem o modal (AC-PG-52).
  8. **O widget da limpeza automática leva ao Histórico.** No protótipo ele só tem "Configurar"; a regra `management-home-widgets` pede o detalhamento (AC-PG-55).
  9. **Rotas e identificadores em inglês** (regra de idioma do código). "Saúde" e os demais nomes são texto de interface; `#/saude` e `#/configuracoes` não viram rotas.

## Visual identity

- identity: .aioson/context/identity.md (escopo de projeto, decisão F13: a identidade do app reusada).
- O que ela restringe nesta feature:
  - registro Technical, borders-only sobre tinta quente;
  - Inter na estrutura e JetBrains Mono nos valores da máquina (porcentagens, GB, PIDs, horários, comandos);
  - "Tinta & Ouro + Zinco", com zinco para o degrau ativo e perigo para a emergência;
  - **ouro só no gate do modo ausente**, em "Estou saindo…" e em "Ligar modo ausente";
  - movimento só como feedback de estado, de 120 a 220 ms;
  - a contagem da emergência é o único movimento autoral e fica estática com `prefers-reduced-motion` (AC-PG-34).
- Anti-goals do manifesto: velocímetro, nota de saúde de 0 a 100, botão "turbo" ou "liberar RAM", medidores circulares e ação automática sem alvo, motivo e, quando dá, desfazer.

## Business Rules

| Rule | Statement | Kind | Applies to | Source |
|---|---|---|---|---|
| RULE-01 | Itens do "nunca tocar" nunca são pausados nem encerrados por nenhum caminho, nem dentro de árvore pausada ou encerrada; o freio é permitido | invariant | CAP-relief-ladder, CAP-emergency, CAP-ai-advisor | F5; Tema 2 |
| RULE-02 | As CLIs de agente (`claude`, `codex`) nunca são alvo de encerramento; o alvo é o trabalho sob elas | invariant | CAP-emergency, CAP-relief-ladder | F3 esclarecido |
| RULE-03 | O app só age em processos do Play: descendentes vivos do `aioson-play.exe` e órfãos do Play (Definições). O resto é só informação | rule | CAP-play-trees | F10; Tema 2 |
| RULE-04 | A IA não executa nada: o app valida cada ação contra modo, degrau, "nunca tocar" e a leitura atual (PID e horário de criação); o degrau 4 exige emergência já declarada pela regra | invariant | CAP-ai-advisor | R-03; Tema 6 |
| RULE-05 | A autoridade de cada degrau segue a tabela da escada para o modo atual | rule | CAP-relief-ladder, CAP-emergency, CAP-away-mode | R-01, R-04 |
| RULE-06 | Sem confirmação só sai item regenerável após a revisão da IA, com ação apagar ou comando oficial, sem proteção, de projeto inativo e sem processo do Play, sem elevação; cache compartilhado só sem processo da ferramenta rodando. Incertos e protegidos esperam o dono. Exceção à RULE-01 e ao AC-24 da `c-drive-space-guard` só para isso e com a opção ligada | invariant | CAP-auto-clean | R-02 ampliado; PROM-017 |
| RULE-07 | Toda pausa tem teto. Pausas, freios e tetos de CPU ficam gravados em disco antes de agir; ao iniciar e ao sair, o app retoma as pausas, devolve as prioridades e tira os tetos | invariant | CAP-relief-ladder, CAP-emergency | Risco 12 |
| RULE-08 | Toda ação é registrada com métrica, limiar, árvore, modo, quem decidiu e memória e CPU antes e depois | rule | feature-wide | Tema 3 |
| RULE-09 | Segredos de linhas de comando são removidos antes de mostrar, registrar ou enviar à IA | invariant | CAP-play-trees, CAP-ai-advisor, CAP-session-notice | Risco 9 |
| RULE-10 | Uma notificação no início do episódio (memória crítica ou CPU saturada), uma na emergência e uma no fim quando houve ação. "Desfazer" só aparece para ação reversível | rule | CAP-pressure-alerts | Risco 7 |
| RULE-11 | Nenhuma ação de pressão nem a limpeza automática pedem elevação | invariant | feature-wide | F11 da `c-drive-space-guard` |
| RULE-12 | Um aviso de sessão vai só para a sessão de origem, uma vez | rule | CAP-session-notice | PROM-013 |
| RULE-13 | Nenhuma ação usa dado velho: leitura falhada impede ação nova e desarma a contagem; ação destrutiva confere alvo e condição ao executar | invariant | CAP-relief-ladder, CAP-emergency, CAP-ai-advisor, CAP-auto-clean | Risco 2 |
| RULE-14 | A emergência é limitada: um alvo por vez, 30 s de espera depois de cada encerramento, no máximo 3 por episódio, e uma recusa não troca de alvo | invariant | CAP-emergency | Risco 13 |
| RULE-15 | Pausar, todo "Encerrar" manual, remover item do "nunca tocar" e "Tirar de nunca tocar" confirmam num modal do design system, nunca num diálogo nativo | rule | CAP-relief-ladder, CAP-pressure-settings | `status-change-confirmation` |

## Decision Branches

| Branch | Condition | Expected behavior | AC |
|---|---|---|---|
| BR-01 | O spike mostra agente abortando com o comando pausado | O degrau 2 pede confirmação nos dois modos | AC-PG-36 |
| BR-02 | O Windows ou o antivírus recusa uma ação | Falha com motivo, no máximo mais uma tentativa; no degrau 4 o alvo não muda | AC-PG-19 |
| BR-03 | O Efficiency mode aplicado de fora não se mantém | O app reaplica a cada leitura enquanto a pressão durar | AC-PG-11 |
| BR-04 | Emergência sem trabalho pesado no Play | Nada é encerrado; a Saúde diz "nada que o app possa encerrar" | AC-PG-20 |
| BR-05 | O maior trabalho está no "nunca tocar" | O culpado passa para o próximo trabalho pesado permitido | AC-PG-20 |
| BR-06 | O dono cancela a emergência | Registra e arma de novo em 2 min se continuar | AC-PG-22 |
| BR-07 | Emergência com o modo ausente ligado | Encerra na hora, sem contagem, depois da mesma conferência | AC-PG-23 |
| BR-08 | Memória em emergência | Nenhuma chamada de IA nova | AC-PG-40 |
| BR-09 | IA desligada, ausente, com erro ou fora do tempo | Só regras, e a Saúde mostra "só regras" | AC-PG-43 |
| BR-10 | A IA indica uma ação que o modo só faz com confirmação | Vira proposta com botão, marcada "sugerida pela IA" | AC-PG-41 |
| BR-11 | O aviso de disco cruza com a pressão alta | A limpeza espera; com o disco no crítico, roda com I/O em baixa prioridade | AC-PG-46 |
| BR-12 | O item fica num projeto com processo do Play rodando | O item fica fora da limpeza automática | AC-PG-44 |
| BR-13 | O item exige elevação | O item fica fora da limpeza automática e continua na Revisão | AC-PG-44 |
| BR-14 | Sem hook, ou sem entrega em 30 min | "não entregue", com o caminho para instalar | AC-PG-28 |
| BR-15 | O app ou o Windows parou com pausa, freio ou teto ativo | Ao iniciar, desfaz tudo | AC-PG-17 |
| BR-16 | Teclado ou mouse depois de 10 min ocioso no modo ausente | Abre o resumo da ausência e pergunta se desliga | AC-PG-38 |
| BR-17 | O Windows reinicia antes do fim do modo ausente | Com o início com o Windows ligado, volta após o logon até o fim | AC-PG-37 |
| BR-18 | O Play não está rodando | A Saúde mostra "O Play não está aberto." e mantém memória, CPU e fora do Play | AC-PG-33 |
| BR-19 | Cache compartilhado (registry do Cargo, store do pnpm, navegadores do Playwright) com processo da ferramenta rodando | Fica fora, conferido também ao executar | AC-PG-44 |
| BR-20 | Na hora de encerrar, a emergência passou ou o alvo mudou | Não encerra e registra o motivo | AC-PG-21 |
| BR-21 | A leitura dos processos falha | Memória e CPU continuam medidas, mas a escada não age até a próxima leitura boa | AC-PG-33 |
| BR-22 | A leitura de memória e CPU falha | Nenhuma ação nova, e uma contagem em curso é desarmada | AC-PG-33 |
| BR-23 | O episódio chega a 3 encerramentos de emergência | O app para de encerrar no episódio e notifica | AC-PG-24 |
| BR-24 | A resposta da IA cita um processo que terminou ou mudou | A ação é descartada e registrada | AC-PG-41 |
| BR-25 | O servidor está declarado no `.aioson/preview.json` | Nunca conta como esquecido | AC-PG-07 |
| BR-26 | Emergência com chamada de IA em curso | A chamada é cancelada e a resposta descartada | AC-PG-40 |
| BR-27 | Início com o Windows desligado | O modal do modo ausente avisa que um reinício desliga a proteção | AC-PG-35 |

## Acceptance Criteria

| AC | CAP | Observable behavior | Evidence |
|---|---|---|---|
| AC-PG-01 | CAP-pressure-monitor | Com o app rodando, mesmo com a janela fechada, memória física, commit e CPU são lidos a cada 2 s, e a Saúde mostra a última leitura | cargo test (relógio falso) + smoke real |
| AC-PG-02 | CAP-pressure-monitor | Os estados de memória entram e saem exatamente nos níveis da tabela de Definições: 79% normal, 80% atenção, 90% crítico, 95% por 10 s emergência; do crítico, a saída é abaixo de 85% | cargo test (tabela de leituras) |
| AC-PG-03 | CAP-pressure-monitor | CPU a 100% por 59 s não muda o estado; ≥ 90% por 60 s vira "CPU saturada" e sai abaixo de 85% por 60 s; ≥ 98% por 5 min com o freio aplicado vira emergência de CPU | cargo test (série sintética) |
| AC-PG-04 | CAP-pressure-monitor | Monitor e decisões rodam no núcleo, acima dos processos freados e com a janela fechada; em 10 min de leitura normal, o Clean Dev usa < 1% de CPU | medição manual no app real |
| AC-PG-05 | CAP-play-trees | Cada árvore de trabalho (Definições) aparece como "cargo build · aioson-play", com RAM, CPU, processos, idade e MB/min; cada CLI de agente é uma árvore própria; um processo criado antes do suposto pai não entra | cargo test (tabela de processos falsa) + smoke real |
| AC-PG-06 | CAP-play-trees | O detalhe mostra a sessão de origem: a CLI de agente acima ("claude · sessão do aioson-play") ou "terminal do Play" | cargo test |
| AC-PG-07 | CAP-play-trees | Órfão do Play, esquecido e duplicado são marcados com o motivo ("esquecido: porta 5173 aberta, sem terminal do Play há 46 min") só pelas Definições. O preview do `.aioson/preview.json` e dois `cargo build` no mesmo target não são marcados | cargo test |
| AC-PG-08 | CAP-play-trees | "Fora do Play" lista nome e memória, sem botões de ação, incluindo processos de pai morto que o app nunca viu no Play (RULE-03) | cargo test + vitest |
| AC-PG-09 | CAP-play-trees | Token, `--password=`, URL com usuário e senha e variáveis `*_TOKEN`, `*_KEY` e `*_SECRET` aparecem como `•••` na tela, no log, no retrato da IA e no aviso à sessão (RULE-09) | cargo test |
| AC-PG-10 | CAP-relief-ladder | Com o freio preventivo ligado, compilador ou test runner novo do Play fica abaixo do normal em até 2 leituras, sem Efficiency mode; desligado, os novos ficam normais e os já freados voltam | cargo test + smoke real (prioridade lida de volta) |
| AC-PG-11 | CAP-relief-ladder | No início do episódio, a árvore do degrau 1 recebe prioridade abaixo do normal e Efficiency mode em até 2 leituras, com o alvo na escada; 60 s fora da pressão, o freio sai, e compiladores e test runners voltam ao preventivo quando ligado (RULE-05) | cargo test + smoke real (prioridade e EcoQoS lidos de volta) |
| AC-PG-12 | CAP-relief-ladder | "Desfazer" ou "Soltar freio" tira o freio como no AC-PG-11; no episódio, a árvore não é freada de novo sozinha e mostra "desfeito por você" com "Frear de novo" | cargo test + vitest |
| AC-PG-13 | CAP-relief-ladder | Presente, com 2 trabalhos pesados e crítico após o degrau 1, a escada propõe "Pausar {mais novo}…"; o modal diz até quando e que o agente vê o comando parado; "Cancelar" não pausa. Retoma com o fim do outro, memória abaixo da atenção, "Retomar agora" ou o teto, e não é pausada de novo no episódio (RULE-05, RULE-07) | cargo test + vitest (confirmar e cancelar) + smoke real |
| AC-PG-14 | CAP-relief-ladder | Só com memória crítica ou CPU saturada, o degrau 3 mostra "Encerrar os N…"; presente, o modal lista processos e motivos; confirmar encerra e mostra a memória devolvida; cancelar não encerra | vitest (confirmar e cancelar) + cargo test |
| AC-PG-15 | CAP-relief-ladder | Item do "nunca tocar" nunca é pausado ou encerrado por nenhum caminho, nem dentro de árvore pausada ou encerrada; na árvore protegida, "Encerrar" e "Pausar" ficam desabilitados com o motivo e "Frear" continua (RULE-01) | cargo test (validador com cada caminho) + vitest |
| AC-PG-16 | CAP-relief-ladder | "Frear", "Pausar", "Retomar", "Encerrar" e "Nunca tocar" funcionam no detalhe; todo "Encerrar" abre "Encerrar {comando} em {projeto}?", e em trabalho de agente diz que o passo vai falhar e qual sessão será avisada; fora da emergência é o único caminho para encerrar trabalho ativo (RULE-15) | vitest (confirmar e cancelar) + smoke real |
| AC-PG-17 | CAP-relief-ladder | Morto à força com pausa, freio ou teto ativos, o app retoma, devolve prioridades e tira o teto ao iniciar; ao sair normalmente, faz o mesmo antes (RULE-07) | cargo test (diário de ações) + smoke real (matar o app) |
| AC-PG-18 | CAP-relief-ladder | Cada ação grava no log de auditoria a métrica, o limiar, a árvore, o modo, quem decidiu (regra, IA ou dono) e a memória e a CPU antes e depois (RULE-08) | cargo test |
| AC-PG-19 | CAP-relief-ladder | Ação recusada pelo Windows ou antivírus aparece com o motivo e tem no máximo mais uma tentativa no episódio; a escada segue, e no degrau 4 o alvo não muda (RULE-14) | cargo test (ação que falha) |
| AC-PG-20 | CAP-emergency | Emergência e culpado seguem as Definições, nunca uma CLI de agente; sem trabalho pesado permitido, nada é encerrado e a Saúde diz "nada que o app possa encerrar", com o maior consumo de fora do Play (RULE-01, RULE-02) | cargo test |
| AC-PG-21 | CAP-emergency | Presente, um aviso por cima das janelas mostra "Encerrando {comando} em {projeto} em 15 s" com "Cancelar" e "Encerrar agora"; a contagem roda no núcleo mesmo sem janela; aos 15 s, encerra só se emergência e alvo continuam, senão registra o motivo (RULE-13) | cargo test (contagem e conferência no núcleo) + smoke real |
| AC-PG-22 | CAP-emergency | "Cancelar" desarma, a escada mostra "cancelada por você às HH:MM", e o app arma de novo em 2 min se a emergência continuar | cargo test + vitest |
| AC-PG-23 | CAP-emergency | Com o modo ausente, a emergência encerra o culpado na hora, sem contagem, depois da mesma conferência do AC-PG-21 | cargo test |
| AC-PG-24 | CAP-emergency | Depois do encerramento, a Saúde mostra "Pressão aliviada." com a memória antes e depois e o estado do aviso; o app espera 30 s antes de outra emergência e, com 3 no episódio, para de encerrar e notifica (RULE-14) | cargo test + vitest + smoke real |
| AC-PG-25 | CAP-emergency | Na emergência de CPU, a árvore com mais CPU recebe teto de 50% da máquina, que sai após 60 s fora da saturação ou em "Desfazer"; só um processo descontrolado (Definições) é encerrado, com a mesma contagem e conferência | cargo test + smoke real com processo em laço |
| AC-PG-26 | CAP-session-notice | "Aviso às sessões dos agentes" mostra cada CLI como instalado, não instalado ou "confie em /hooks" (Codex); "Instalar" abre um modal que nomeia o arquivo, preserva o conteúdo e guarda cópia; "Remover" tira só a entrada do Clean Dev; arquivo ilegível não muda nada e mostra o motivo; sem o Clean Dev ou os dados dele, o hook sai sem erro nem texto em < 1 s | cargo test (mescla preservando o conteúdo; hook sem o app) + vitest |
| AC-PG-27 | CAP-session-notice | Com o hook, depois de encerrar ou pausar um trabalho, o próximo resultado de comando da sessão de origem traz em pt-BR o que aconteceu, a métrica, o limiar e a sugestão ("repita com --workers=2…"); outra sessão do projeto não recebe, e o aviso não se repete (RULE-12) | cargo test (casamento com a sessão) + smoke manual com sessões reais do Claude Code e do Codex |
| AC-PG-28 | CAP-session-notice | Na Saúde e no relatório, o aviso mostra "aguardando o próximo comando da sessão", "entregue a {CLI} às HH:MM" ou, sem hook ou depois de 30 min, "não entregue", com o caminho para instalar | vitest + cargo test |
| AC-PG-29 | CAP-pressure-alerts | Notificações só no início do episódio, na emergência e no fim com ação, nunca por leitura; dizem o que cruzou, a árvore que mais pesa e a ação; "Desfazer" só para ação reversível; "Ver detalhes" abre a Saúde (RULE-10) | cargo test (deduplicação por episódio) + smoke real |
| AC-PG-30 | CAP-pressure-alerts | O ícone e o tooltip da bandeja mostram o pior estado entre disco e pressão; o popover mostra C:, memória e CPU e liga ou desliga o modo ausente | vitest + smoke real |
| AC-PG-31 | CAP-pressure-alerts | O Painel mostra a faixa de pressão com o estado, a memória %, a CPU %, "N trabalho freado" ou "nada freado" e "modo ausente ligado/desligado"; ela muda com a leitura e "Abrir Saúde" leva à Saúde | vitest (faixa reage a uma leitura nova) |
| AC-PG-32 | CAP-health-tab | "Saúde" vem depois de Painel e mostra: régua de memória e CPU com os limiares configurados e o gravador de 10 min; escada com estado e ação de cada degrau; árvores com detalhe (comando sem segredos, pasta, processos, sessão, ações); "Fora do Play" | vitest + smoke real |
| AC-PG-33 | CAP-health-tab | Estados: carregando ("Lendo memória, CPU e a árvore de processos do Play…"), "O Play não está aberto.", "Não deu para ler os processos." (memória e CPU seguem, escada parada), "Não deu para ler a memória e a CPU." (sem ação, contagem desarmada), normal, crítico, emergência, ausente e resolvido; erros com "Tentar de novo"; texto além da cor (RULE-13) | vitest (um teste por estado) + cargo test |
| AC-PG-34 | CAP-health-tab | As barras da régua têm `role="meter"` com o valor atual, toda ação é alcançável pelo teclado, os modais prendem o foco e `Esc` cancela; com `prefers-reduced-motion`, a contagem fica estática e mostra os segundos | vitest + verificação manual de acessibilidade |
| AC-PG-35 | CAP-away-mode | "Estou saindo…" (Saúde ou bandeja) abre o modal com 2 h, 4 h, 8 h, até eu voltar e o que o app pode e não pode fazer, avisando quando o início com o Windows está desligado; "Ligar modo ausente" mostra "Modo ausente até HH:MM" em todas as telas e na bandeja | vitest + smoke real |
| AC-PG-36 | CAP-away-mode | Com o modo ausente, os degraus 1 e 3 agem sem confirmação; o 2 também, salvo o BR-01; o 4 só na emergência e sem contagem. O "nunca tocar" e os incertos do C: continuam intocados (RULE-05) | cargo test |
| AC-PG-37 | CAP-away-mode | O modo termina no fim da duração ou em "Desligar" (faixa, Saúde ou bandeja). Se o app reiniciar antes do fim, ele volta ligado; depois de um reinício do Windows, volta após o logon quando o início com o Windows está ligado | cargo test + smoke real (reiniciar o app) |
| AC-PG-38 | CAP-away-mode | Com o modo ligado, teclado ou mouse depois de 10 min ociosos abrem "Enquanto você estava fora" (episódios, ações, travamentos e pendências) com "Ver relatório", "Manter ligado" e "Desligar" | cargo test + vitest |
| AC-PG-39 | CAP-away-mode | O relatório mostra período, linha do tempo (hora, degrau, alvo, motivo, resultado), espaço liberado, avisos às sessões, pendências e o gravador antes de uma parada; vazio, "Nada aconteceu enquanto você estava fora." | vitest (com ações e vazio) + smoke real |
| AC-PG-40 | CAP-ai-advisor | Com o crítico 30 s depois do degrau 1 e a memória abaixo da emergência, o app faz no máximo uma chamada por episódio ao provedor configurado, sem sessão persistida e com um retrato só de metadados. Ao declarar a emergência, cancela a chamada em curso e descarta a resposta | cargo test (gatilho, retrato e cancelamento) + smoke real |
| AC-PG-41 | CAP-ai-advisor | Resposta validada pelo schema; ação fora da lista, contra o "nunca tocar", subindo de degrau ou com alvo que mudou é descartada e registrada; o que o modo permite sem confirmação roda como "sugerido pela IA" com a explicação; o resto vira proposta com botão (RULE-04) | cargo test |
| AC-PG-42 | CAP-ai-advisor | Uma sugestão de configuração da IA para o episódio (por exemplo, rodar o Playwright com 2 workers) aparece como guia com o passo a passo e não aplica nada | vitest |
| AC-PG-43 | CAP-ai-advisor | Com a IA conselheira desligada, sem provedor, com erro ou fora do tempo, a escada segue só com regras e a Saúde mostra "só regras" | cargo test |
| AC-PG-44 | CAP-auto-clean | Ligada, em qualquer modo, depois da análise do cruzamento do aviso (inclusive ao abrir o app já abaixo dele) e da revisão da IA quando roda, apaga sem confirmação só a seleção da RULE-06; ficam na Revisão itens de projeto com processo do Play, caches compartilhados em uso e os que pedem elevação (RULE-06, RULE-11) | cargo test |
| AC-PG-45 | CAP-auto-clean | Cada item é revalidado e tem as exclusões conferidas de novo na hora de sair, e o comando oficial é usado quando existe. O lote aparece no Histórico marcado "automático", e uma notificação diz o espaço liberado com "Ver no Histórico" (RULE-13) | cargo test + smoke real |
| AC-PG-46 | CAP-auto-clean | Com memória ou CPU acima do normal, a limpeza automática espera; com o disco no crítico, roda mesmo assim, com I/O em baixa prioridade | cargo test |
| AC-PG-47 | CAP-auto-clean | Com a limpeza automática desligada, nada é apagado sem a confirmação do lote (RULE-06) | cargo test |
| AC-PG-48 | CAP-flight-recorder | Os últimos 10 min de amostras do sistema e das 5 árvores mais pesadas ficam em disco e alimentam o gráfico da régua | cargo test (janela rolante) |
| AC-PG-49 | CAP-flight-recorder | Depois de uma parada inesperada do app ou do Windows, a Saúde e o relatório mostram "Antes da última parada", com o gráfico e o que estava no pico | cargo test + smoke real (matar o app) |
| AC-PG-50 | CAP-pressure-settings | Atenção, crítico e emergência (50 a 99, crescentes), CPU saturada (50 a 100%), janela (10 a 600 s) e pausa (1 a 15 min) aceitam só dígitos, validam ao sair e ao salvar com erro ao lado e `aria-invalid` ("A emergência precisa ficar acima do crítico (90%)."), valem após "Salvar" e voltam em "Restaurar padrões" | vitest (preencher o formulário) + cargo test (validação no domínio) |
| AC-PG-51 | CAP-pressure-settings | Freio preventivo, limpeza automática do regenerável e IA conselheira vêm ligados, valem na hora e mantêm o estado depois de reabrir o app | vitest + cargo test |
| AC-PG-52 | CAP-pressure-settings | "Nunca tocar": embutidos com cadeado e sem "Remover"; "Adicionar" aceita `.exe` ou pasta (máscara de caminho de Configurações) e recusa vazio ("Digite um executável ou uma pasta."), formato inválido e duplicado ("Esse item já está na lista."); na árvore, guarda "{executável} em {pasta}"; `.exe` casa pelo nome, pasta pelo cwd ou caminho, o par pelos dois; "Remover" e "Tirar de nunca tocar" confirmam em modal; persiste (RULE-15) | vitest (adicionar, recusar, confirmar e cancelar a remoção) + cargo test |
| AC-PG-53 | CAP-relief-ladder | Nenhuma ação de pressão nem a limpeza automática abre o UAC; ação que exigiria administrador falha com o motivo (RULE-11) | cargo test + smoke real |
| AC-PG-54 | CAP-auto-clean | Ligada, os textos de "nada sai sem você" (notificação do crítico de disco, segurança em Configurações, Revisão) nomeiam a exceção do regenerável; desligada, voltam os atuais; o lote automático tem caminho próprio e o confirmado não muda (RULE-06) | vitest (textos com a opção ligada e desligada) + cargo test |
| AC-PG-55 | CAP-auto-clean | Ligada, "o que precisa de você" mostra os incertos esperando revisão ("O regenerável já sai sozinho."), e o widget "limpeza automática do regenerável" mostra GB, hora e itens da última, leva ao Histórico filtrado nela e tem "Configurar"; sem nenhuma, "Nenhuma limpeza automática ainda." | vitest (widgets reagem a um lote novo) |

## Open questions

1. **[bloqueia o fechamento das fases do @planner, não o PRD] Spike curto** (F11, perguntas 2, 4 e 8), com o resultado em `researchs/`. Ele verifica:
   - se os agentes aguentam um `cargo build` suspenso por 2 a 5 min (senão, BR-01);
   - a reação do Kaspersky a prioridade, EcoQoS, suspensão, teto de CPU e encerramento;
   - se o EcoQoS aplicado de fora se mantém (BR-03);
   - se o teto de CPU pode ser desfeito depois de uma queda do app (RULE-07);
   - se um comando encerrado à força chega ao Claude Code como `PostToolUseFailure` e ao Codex como `PostToolUse`;
   - se um `cargo build` normal do aioson-play satura a CPU com os padrões.
2. **[não bloqueia] Pergunta 16:** a temperatura sem driver. Se der, a PROM-016 volta numa versão seguinte.
3. **[dependência, não bloqueia o PRD]** A limpeza automática usa o catálogo, a análise, a revisão da IA, a revalidação e o Histórico da `c-drive-space-guard`, e a volta após reinício (AC-PG-37) depende do AC-49 dela, pendente. O @planner põe essas fases depois do fechamento dela (risco 11).
4. **[não bloqueia]** A exceção à RULE-01 e ao AC-24 da `c-drive-space-guard` fica na RULE-06 e no AC-PG-54, sem editar os artefatos dela; o código e os testes de "nada sai sem confirmação" mudam aqui só para essa seleção.
