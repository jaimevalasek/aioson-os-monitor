---
slug: c-drive-space-guard
created_at: 2026-12-03
updated_at: 2026-12-03
source_plans: ["conversational"]
---

# Briefing — Guardião de espaço do C: (Clean Dev)

## Context

O dono desenvolve no Windows 11 Pro com um fluxo pesado de ferramentas de dev: Tauri/Rust (`aioson-play`), monorepos Node/pnpm (`aioson-play-online` e mais ~70 projetos com `node_modules` em `C:\dev`), WSL, Docker Desktop, Playwright e CLIs de IA (Claude Code e Codex). Esse fluxo gera lixo regenerável continuamente no `C:`. O dono já teve que mover as distros WSL para o `D:` para sobreviver. O `D:` e o `E:` têm espaço de sobra.

Projeto: app desktop pessoal instalável (Tauri 2 + Svelte/TS, ver `.aioson/context/project.context.md`), classificação SMALL. Não é app do AIOSON Play.

**Fotografia do disco em 2026-12-03 (medida nesta sessão, somente leitura):**

| Drive | Usado | Livre |
|---|---|---|
| `C:` | 424,7 GB | 40,1 GB |
| `D:` | 2.885,1 GB | 840,9 GB |
| `E:` | 1.524,8 GB | 338,2 GB |

**Maiores ocupantes de lixo regenerável ou suspeito no `C:` (medidos):**

| Fonte | Caminho | Tamanho | Observação |
|---|---|---|---|
| Disco virtual do Docker Desktop | `C:\WSL\DockerDesktopData\disk\docker_data.vhdx` | **118,33 GB** | `docker system df`: 47 imagens (20,68 GB recuperáveis), 379 entradas de build cache (46,07 GB, 14,98 GB marcados como recuperáveis, 0 ativas), 34 volumes (2,87 GB recuperáveis), 18 containers (0,73 GB recuperáveis). O `.vhdx` dinâmico não encolhe sozinho após o prune. |
| Build do Cargo (Tauri) | `C:\dev\aioson-play\src-tauri\target` | **19,57 GB** | Tem `CACHEDIR.TAG`, o marcador padrão de diretório de cache. Projeto em desenvolvimento ativo. |
| Store do pnpm | `%LOCALAPPDATA%\pnpm` | 7,54 GB | Compartilhado por vários projetos. |
| Sessões do Codex | `%USERPROFILE%\.codex\sessions` | 5,65 GB | Total de `.codex` = 8,09 GB (inclui `packages` 1,2 GB e `.sandbox-bin` 0,5 GB). |
| Projetos/sessões do Claude Code | `%USERPROFILE%\.claude\projects` | 4,47 GB | Total de `.claude` = 4,66 GB. **Contém pastas `memory/` que não podem ser apagadas.** |
| Artefatos de release | `C:\dev\aioson-play\release-artifacts` | 3,54 GB | Pode ser a única cópia de um build distribuído. |
| Navegadores do Playwright | `%LOCALAPPDATA%\ms-playwright` | 2,49 GB | Regenerável (`npx playwright install`). |
| Toolchains Rust | `%USERPROFILE%\.rustup\toolchains` | 2,06 GB | Necessário para compilar; só toolchains antigas são lixo. |
| Registry do Cargo | `%USERPROFILE%\.cargo\registry` | 1,86 GB | Regenerável (re-download). |
| Runtime do AIOSON no Play | `C:\dev\aioson-play\.aioson` | 1,47 GB | Contém `aios.sqlite` e logs de build. |
| Temp do usuário | `%LOCALAPPDATA%\Temp` | 1,32 GB | — |
| `node_modules` | 73 pastas em `C:\dev` (prof. ≤ 4) | `aioson-play` 0,99 GB; `aioson-play-online` 0,82 GB; demais não medidos | Regeneráveis (`pnpm install`). |
| Config/cache do Docker CLI | `%USERPROFILE%\.docker` | 0,98 GB | — |
| Pasta espúria por bug de caminho | `C:\dev\aioson-play-online\C:\Program Files\Git\home\jaime` | ~0 MB | Criada por conversão de caminho do Git Bash/MSYS. Sinal de bug de ferramenta. |

Locais do Windows medidos e hoje irrelevantes: `C:\Windows\Temp` (1 MB), `SoftwareDistribution\Download` (0 MB), `Windows.old` (inexistente), Lixeira (69 MB), caches do VS Code (~340 MB somados).

**WSL (registro `Lxss`):** `Ubuntu`, `aioson-crp-validation` e `aioson-vps-bench` já estão no `D:`. Só `docker-desktop` continua no `C:` (`C:\WSL\DockerDesktopData`). Ou seja, o problema de WSL que o dono descreveu hoje é, na prática, o **disco do Docker Desktop**.

**Ferramentas de IA disponíveis na máquina:** Claude Code 2.1.322 (`claude -p`, `--output-format`, `--json-schema`, `--allowedTools`/`--disallowedTools`) e Codex CLI 0.173.0 (`codex exec`, `--sandbox read-only`, `--output-schema`, `--json`). As duas suportam execução headless com saída estruturada e modo somente leitura.

**Decisões do dono nesta sessão (2026-12-03):**
- D-01 **Papel da IA:** revisora de candidatos. Um scanner Rust acha os candidatos por regras; a IA recebe só metadados e classifica o risco e explica. Investigação livre fica de fora do MVP.
- D-02 **Modo de exclusão:** por categoria. O regenerável é apagado de vez após a confirmação. O incerto vai para uma quarentena no `D:` e expira em N dias. Motivo: a Lixeira fica no próprio `C:` e não libera espaço.
- D-03 **Docker:** recomendar mover a imagem de disco para o `D:` (passo guiado, uma vez) **e** oferecer prune + compactação do `.vhdx` como limpeza.
- D-04 **Gatilho:** dois níveis configuráveis. Aviso em ~15 GB livres (ícone amarelo e análise em segundo plano) e crítico em 5 GB (notificação e lista pronta).
- Regra fixa do dono, não negociável: **nunca apagar sozinho, sempre com confirmação do usuário**.

## Problem

**JTBD:** Quando o `C:` vai enchendo por causa de lixo que o meu próprio fluxo de dev gera (build do Cargo, `node_modules`, disco do Docker, caches de pnpm/Playwright, sessões das CLIs de IA, temp), eu quero ser avisado antes de travar e receber uma lista explicada do que pode sair com segurança, **para recuperar dezenas de GB em minutos sem caçar pastas na mão e sem apagar algo que eu precise.**

Dor atual:
- O espaço some sem aviso. O dono só percebe quando o Windows já está sem espaço, e às vezes no meio de um build.
- O maior ocupante (118 GB do Docker) é invisível no Explorer. Ele fica num `.vhdx` que **não encolhe** depois do `docker system prune`, então a limpeza "óbvia" não devolve espaço ao `C:`.
- O que é lixo e o que é valioso fica misturado na mesma árvore. `target` (19,6 GB, regenerável) e `release-artifacts` (3,5 GB, talvez única cópia) estão no mesmo projeto. `.claude\projects` mistura transcrições antigas com a pasta `memory/`.
- Paliativo atual: mover coisas para o `D:` manualmente (feito com o WSL) e apagar na mão, sem saber o custo de regenerar.

Custo de não agir: builds e containers falham por falta de espaço; o Windows fica instável abaixo de poucos GB; e o dono perde tempo de desenvolvimento com faxina manual recorrente.

## Proposed solution

Direção recomendada: **Opção A** de `solution-options.md` (scanner por regras + IA revisora + fila de confirmação), com a Opção C embutida como fallback sem IA e a Opção D aplicada ao Docker. A escolha bate com D-01 a D-04. O @product decide o escopo final.

Fluxo proposto:

1. **Monitorar.** O app roda na bandeja e lê o espaço livre do `C:` periodicamente. Ícone verde/amarelo/vermelho conforme os limites de aviso (~15 GB) e crítico (5 GB), ambos configuráveis.
2. **Varrer.** Ao cruzar o aviso, ou quando o usuário pede "Analisar agora", um scanner Rust percorre `C:\dev\**` e os locais conhecidos, aplicando um catálogo de regras embutido (ver Tema 2). Cada achado vira um **candidato** com caminho, tamanho, idade, regra, categoria e sinal de "projeto ativo".
3. **Revisar com IA.** Os metadados dos candidatos (nunca o conteúdo dos arquivos) vão para `claude -p` ou `codex exec` em modo somente leitura, com resposta validada por JSON Schema. Por candidato, a IA devolve: risco, explicação em pt-BR, se é regenerável, custo de regenerar e recomendação (apagar / quarentena / manter). Provedor (F1): seletor nas configurações, com Claude Code como padrão; se a chamada falhar ou não houver login, o app tenta o Codex e, sem nenhum dos dois, segue só com as regras. Ao cruzar o aviso, a varredura e a revisão por IA rodam automaticamente em segundo plano, com uma chamada agrupada por cruzamento (F3). A lista por regras aparece primeiro e as explicações da IA chegam depois (F12).
4. **Confirmar.** Na fila de revisão, o usuário vê o total recuperável, filtra por categoria ou risco, ajusta a seleção (projetos ativos e itens protegidos nunca vêm pré-selecionados) e confirma o lote. **Nada é removido sem esse clique.**
5. **Executar.** O app, e não a IA, executa o lote: o regenerável é apagado de vez e o incerto vai para a quarentena no `D:`. Mostra o progresso, as falhas por item (arquivo em uso, acesso negado) e o espaço liberado de fato.
6. **Docker.** Um card próprio mostra o `.vhdx` de 118 GB no `C:` e oferece (a) prune de imagens, build cache, volumes e containers sem uso, seguido de compactação do `.vhdx`, e (b) um guia para mover a imagem de disco para o `D:`, o que resolve a causa.
7. **Lembrar.** Histórico de limpezas, quarentena com restaurar/expirar e lista de caminhos protegidos.

Decisões da rodada 1 de refinamento sobre os candidatos do `expansion-scout.md`: o custo de regenerar entra no MVP como campo da resposta da IA, com um texto fixo por regra para o caso sem IA (F13). O diagnóstico de "quem encheu o C:" fica para a V1 (F14). Regras de limpeza próprias do usuário ficam para a V2; o MVP usa o catálogo embutido, mais "ignorar sempre" e caminhos protegidos (F2). O sinal de projeto ativo, a proteção de artefatos únicos e a detecção de pastas espúrias seguem nos Temas 2 e 5.

Alternativas consideradas e não recomendadas para o MVP: IA investigadora livre (Opção B, candidata a V2) e aplicar automaticamente prevenções como `CARGO_TARGET_DIR` no `D:` (V2).

## Themes

### Tema 1 — Monitoramento e gatilhos
- Leitura periódica do espaço livre do `C:` (padrão: a cada 60 s, configurável; custo desprezível) (F10).
- Dois limites configuráveis (D-04): aviso 15 GB e crítico 5 GB por padrão (F10). Notificação nativa do Windows no crítico.
- A varredura não deve rodar em loop enquanto o disco continuar abaixo do limite: uma análise por cruzamento, mais o botão manual. A análise automática inclui a revisão por IA (F3).
- O app em si deve ser leve na bandeja (baixo uso de CPU/RAM quando ocioso).

### Tema 2 — Catálogo de fontes de lixo (regras embutidas)
Candidatas a regras do MVP, todas evidenciadas na máquina do dono:

| Regra | Detecção | Categoria proposta |
|---|---|---|
| `cargo-target` | pasta `target` com `CACHEDIR.TAG` e `Cargo.toml` no pai | regenerável |
| `node-modules` | `node_modules` com `package.json` no pai | regenerável |
| `pnpm-store` | `%LOCALAPPDATA%\pnpm` (via `pnpm store prune`, não exclusão bruta) | regenerável (comando da ferramenta) |
| `playwright-browsers` | `%LOCALAPPDATA%\ms-playwright` (versões antigas) | regenerável |
| `cargo-registry` | `%USERPROFILE%\.cargo\registry\cache` e `src` | regenerável |
| `rustup-old-toolchains` | toolchains não usadas por nenhum `rust-toolchain` de projeto | incerto |
| `user-temp` | `%LOCALAPPDATA%\Temp` (itens com mais de N dias) | regenerável |
| `windows-temp` | `C:\Windows\Temp`, `SoftwareDistribution\Download` (exige elevação) | regenerável |
| `docker-prune` | imagens dangling, build cache, volumes e containers sem uso (via `docker` CLI) | regenerável (comando da ferramenta) |
| `docker-vhdx-compact` | `docker_data.vhdx` maior que o uso real | operação especial |
| `codex-sessions` | `%USERPROFILE%\.codex\sessions` com mais de 30 dias (F8) | incerto (histórico) → quarentena |
| `claude-transcripts` | transcrições em `%USERPROFILE%\.claude\projects` com mais de 30 dias (F8), **excluindo `memory/`** | incerto (histórico) → quarentena |
| `build-outputs` | `dist`, `coverage`, `test-results` em projetos | regenerável |
| `release-artifacts` | `release-artifacts` em projetos | protegido por padrão |
| `stray-path-dirs` | pastas `C:`/`Program Files` aninhadas dentro de projetos | incerto |

Escopo da varredura (F9): `C:\dev\**` mais os locais do catálogo; raízes extras podem ser adicionadas nas configurações.

**Ampliação do catálogo por pesquisa (nota do dono na F9):** o catálogo deve cobrir também WSL, Docker e as pastas do Windows que costumam acumular lixo (por exemplo, caches, logs e dumps em `AppData\Local` e `AppData\Roaming`). Antes de fechar a lista de regras no PRD, o @product pesquisa os locais comuns de acúmulo no Windows 11 e nas ferramentas de dev e cita as fontes (pergunta 16). A tabela acima é o piso medido, não o teto.

### Tema 3 — Análise com IA (revisora, D-01)
- Entrada: lista de candidatos com metadados (caminho, tamanho, idade, regra, data do último commit do projeto). **Sem conteúdo de arquivos.**
- Saída: JSON validado por schema, com risco, explicação, se é regenerável, custo de regenerar e recomendação.
- Invocação: `claude -p --no-session-persistence --output-format json --json-schema …` com ferramentas desabilitadas, ou `codex exec --ephemeral --sandbox read-only --output-schema …`. As duas flags de não persistir são obrigatórias, para a IA não gerar sessões novas no `C:` (F7).
- Provedor (F1): seletor nas configurações, com Claude Code como padrão e fallback encadeado (Claude Code → Codex → só regras).
- Momento (F3): roda automaticamente ao cruzar o aviso, uma chamada agrupada por cruzamento, e também sob demanda pelo botão "Analisar agora".
- IA lenta (F12): a lista por regras aparece assim que a varredura termina, e as explicações da IA chegam depois e atualizam os itens. Após um timeout (ex.: 120 s), a lista segue sem IA, com o aviso "revisão por IA indisponível".
- Custo de regenerar (F13): campo obrigatório da resposta da IA; sem IA, vale o texto fixo da regra.
- **Limite de autoridade (F11):** a regra define a categoria. A IA só classifica candidatos que o scanner encontrou. Ela pode rebaixar um item (de apagar para quarentena ou manter), mas nunca promover para exclusão definitiva algo que a regra marcou como incerto ou protegido. A IA nunca executa a remoção.
- Fallback: sem IA disponível, o app usa as explicações fixas de cada regra.

### Tema 4 — Revisão e confirmação
- Fila de revisão agrupada por categoria e fonte, com total recuperável no topo.
- Seleção individual e em lote; "ignorar" e "ignorar sempre" (vira caminho protegido).
- Confirmação explícita do lote, com resumo do que será apagado de vez e do que vai para a quarentena. Nada de `confirm()` nativo: modal do próprio design.
- Estado vazio: "nada a limpar" com o espaço atual.

### Tema 5 — Execução segura
- Exclusão por categoria (D-02): o regenerável é apagado de vez; o incerto vai para `D:\CleanDev\quarantine` com retenção padrão de 7 dias (F10), e pode ser restaurado ou expirado. Se o `D:` estiver indisponível, os itens incertos são pulados, nunca apagados de vez.
- **Revalidação antes de executar (F4):** imediatamente antes de remover ou mover, cada item é conferido de novo: existe, a regra ainda casa, não está protegido e o projeto não está ativo. Se falhar, o item é pulado e o motivo aparece no resultado do lote.
- **Quarentena, cancelamento e interrupção (F5):** por item, o app copia, verifica e só então apaga a origem. "Cancelar" para entre itens e mantém o que já foi feito. Ao reabrir depois de uma interrupção (app fechado, queda de energia), o app retoma ou desfaz o item interrompido e mostra o estado do lote.
- **Projeto ativo (F11):** commit ou arquivo modificado nos últimos 14 dias. Itens de projeto ativo nunca vêm pré-selecionados.
- Caminhos protegidos embutidos: pastas `memory/` do Claude Code, credenciais e configs das CLIs (`auth.json`, `config.toml`, `settings.json`), bancos `*.sqlite` ativos, `release-artifacts`, `.git`.
- Tratamento de arquivos em uso (ex.: `target` com `rust-analyzer` rodando, Docker ativo): falha por item, sem abortar o lote.
- Elevação UAC só sob demanda, para operações de sistema (`C:\Windows\Temp`, compactar `.vhdx`). O app roda sem elevação no dia a dia (F11).
- Log de auditoria local: o que foi removido, quando, quanto e por qual regra.

### Tema 6 — Docker e discos virtuais (D-03)
- Mostrar o tamanho físico do `.vhdx` e o uso real dentro dele (`docker system df`).
- Limpeza em etapas explícitas (F6): (1) prune pelos comandos do próprio Docker, com o Docker rodando; (2) confirmação de parada, mostrando os containers em execução; (3) compactação do `.vhdx` com o Docker e o WSL parados, sob elevação; (4) oferta de reiniciar o Docker. O @product cita o procedimento pesquisado na pergunta 7 antes de fechar os critérios de aceite da compactação.
- Prevenção: guia para mudar a "Disk image location" do Docker Desktop para o `D:`, com ganho estimado de ~118 GB no `C:`.
- As distros WSL no `D:` ficam fora do escopo de limpeza do `C:`, mas podem ser exibidas como informação.

### Tema 7 — Instalação e ciclo de vida
- Instalador Windows gerado pelo bundler do Tauri (MSI ou NSIS, a definir).
- Iniciar com o Windows (opcional, configurável), minimizado na bandeja.
- Dados do app (config, histórico, índice da quarentena) em `%APPDATA%`; conteúdo da quarentena no `D:`.

## Risks

1. **Apagar algo valioso por engano** (valor/segurança). `release-artifacts` pode ser a única cópia de um build assinado; `.claude\projects\*\memory\` guarda memória persistente; `aios.sqlite` é estado de runtime. Mitigação: proteção embutida, categoria "incerto" vai para a quarentena, IA sem poder de promover exclusão, confirmação obrigatória.
2. **Prune do Docker não libera o `C:`** (viabilidade). Sem compactar o `.vhdx`, os ~39 GB recuperáveis continuam ocupando o `C:`. Compactar exige parar o Docker e ter permissão de admin, e corromper o disco seria catastrófico (perda de volumes com dados). Mitigação: pesquisar o procedimento oficial (pergunta 7) e exigir o Docker parado com verificação antes.
3. **Limite de 5 GB tarde demais** (viabilidade). Compactar o `.vhdx` e mover itens para a quarentena podem precisar de espaço temporário, e a chamada de IA escreve sessões no próprio `C:`. Mitigado pelo nível de aviso em ~15 GB (D-04); validar se é suficiente.
4. **A própria IA gera lixo no `C:`** (viabilidade). Cada `claude -p`/`codex exec` pode persistir uma nova sessão em `.claude`/`.codex`, que já somam 12,7 GB. Mitigação resolvida (F7): toda chamada usa `claude -p --no-session-persistence` ou `codex exec --ephemeral`, que não gravam sessão em disco.
5. **Privacidade** (viabilidade). Nomes de pastas e projetos vão para o provedor da IA. Mitigação: só metadados, sem conteúdo; opção de rodar sem IA.
6. **Custo e cota da IA** (viabilidade). Usa a assinatura do dono; listas grandes (73 `node_modules`) podem gastar tokens. Mitigação: agrupar candidatos por regra/projeto antes de enviar e limitar o tamanho do lote (pergunta 10).
7. **Remover o build de um projeto ativo** (usabilidade). Apagar o `target` do `aioson-play` força recompilar tudo (minutos). Mitigação: sinal de "projeto ativo", não pré-selecionar e mostrar o custo de regenerar.
8. **Varredura lenta ou pesada** (usabilidade/viabilidade). Medir `C:\dev` com `du` levou vários minutos nesta sessão. Mitigação: varredura incremental, IO em baixa prioridade, não somar dentro de `node_modules` de forma recursiva desnecessária, cache entre varreduras (pergunta 10).
9. **Exclusão direta de caches de ferramenta quebra a ferramenta** (viabilidade). Ex.: apagar o store do pnpm em vez de usar `pnpm store prune`. Mitigação: preferir o comando oficial da ferramenta quando existir.
10. **Mover para a quarentena entre discos é lento** (usabilidade). Copiar dezenas de GB do `C:` para o `D:` leva tempo. Mitigação: só o incerto vai para a quarentena (D-02), com progresso visível.

## Identified gaps

| Dimensão | Hoje | Desejado | Delta mensurável |
|---|---|---|---|
| Visibilidade | O dono descobre que o `C:` encheu quando algo falha | Aviso em ~15 GB e alerta crítico em 5 GB | 0 eventos de "disco cheio" sem aviso prévio |
| Diagnóstico | Caça manual; o Docker de 118 GB é invisível no Explorer | Lista ranqueada por tamanho, com fonte e explicação | Top-10 de fontes identificadas em uma varredura |
| Recuperação | Manual, sem saber o risco | Lote confirmado em poucos cliques | Recuperar ≥ 20 GB em menos de 5 min de interação (hipótese a validar) |
| Segurança | Exclusão manual irreversível | Proteção, quarentena e auditoria | 0 perdas de item protegido |
| Causa raiz | Docker continua crescendo no `C:` | Docker no `D:` | `C:\WSL\DockerDesktopData\disk` ausente ou < 1 GB após a mudança |

**Autoridade visual (sq-002), decidida na F15:** a identidade nasce do protótipo aceito (identity-intent), tendo como referência o Design-DNA v1 "Tinta & Ouro" do dono, em `C:\dev\aioson-com\.aioson\explorations\aioson-ecosystem-identity\runs\variant-d\design-dna\` (`DESIGN-DNA.md`, `tokens.css`, `tokens.json`; a variant-d foi a selecionada naquela exploração). O `identity.md` da mesma exploração traz a paleta azul anterior, que o próprio DNA proíbe, e não vale como referência. O `@refiner` monta o protótipo próprio com esses tokens, consolida o `identity.md` deste projeto depois da aceitação e mantém os anti-objetivos: nada de visual de "otimizador milagroso" de PC e nada de botão único "Limpar tudo" sem revisão.

**Restrições de superfície que viram critérios (sq-003), para o @product transformar em linhas de aceite:** estados vazio, varrendo, IA indisponível, falha parcial e elevação recusada; ícone da bandeja legível em tema claro e escuro; app ocioso com baixo uso de recursos.

## Sources

Não houve pesquisa web nesta sessão. As evidências vêm da medição somente leitura da máquina do dono e da conversa.

- Conversa com o dono, 2026-12-03 (mensagem de abertura do `@briefing` e respostas às 4 decisões D-01 a D-04).
- Sessão de `@setup`, 2026-12-03: app instalável Windows, Rust/Tauri 2 + Svelte/TS (`.aioson/context/project.context.md`).
- `manifest.json` (raiz): "monitorar o drive C: SSD + WSL + Docker + Logs + Caches e limpar sempre que o C: ficar abaixo de 5GB ou como configurado".
- Medições locais: `Get-PSDrive`; `du -sm` (projetos Play); `robocopy /L /BYTES` (caches, CLIs de IA, temp do Windows); `docker system df`; `wsl -l -v`; registro `HKCU\…\Lxss` (BasePath das distros); `Get-ChildItem C:\WSL`; `find` (`CACHEDIR.TAG`, contagem de `node_modules`).
- Versões e flags das CLIs: `claude --version` / `--help`; `codex --version` / `codex exec --help`.
- Artefatos derivados: `solution-options.md`, `expansion-scout.md` (nesta pasta).

### Source Inventory

Briefing conversacional: não há arquivos em `plans/` nem em `researchs/` para inventariar. As fontes não-arquivo estão listadas acima e citadas diretamente no mapa de promessas: a conversa do `@briefing` (2026-12-03), a conversa do `@setup` (2026-12-03) e a declaração do usuário em `manifest.json`. A medição somente leitura da máquina (2026-12-03) está transcrita em `## Context`.

| Source | Path | Type | Role | Fingerprint | Usage | Purpose |
|---|---|---|---|---|---|---|

### Source Promise Map

| PROM | Source | Locator | Approved intent | State |
|---|---|---|---|---|
| PROM-001 | conversa @briefing 2026-12-03 | "quero que este app instalado no computador fique monitorando isso" | Monitorar o `C:` continuamente como app instalado | required |
| PROM-002 | conversa @briefing 2026-12-03 | "no padrão quando o disco C: ficar abaixo de 5GB ele começa analisar e encontrar arquivos para serem removidos" | Ao ficar abaixo de 5 GB (padrão), analisar e encontrar arquivos removíveis. Refinado por D-04 com nível de aviso adicional | required |
| PROM-003 | conversa @briefing 2026-12-03 | "analisar os projetos aioson-play e o aioson-play-online … cache do cargo … outros que possa ficar dentro da pasta c:/dev/**" | Detectar cache de build (Cargo e afins) em `C:\dev\**`, incluindo os dois projetos Play | required |
| PROM-004 | conversa @briefing 2026-12-03 | "o WSL a todo o momento gera muitos arquivos inúteis" | Tratar o crescimento dos discos WSL. Hoje só o `docker-desktop` continua no `C:` (medição em `## Context`) | required |
| PROM-005 | conversa @briefing 2026-12-03 | "também o docker" | Limpar o Docker e, por D-03, guiar a mudança do disco para o `D:` | required |
| PROM-006 | conversa @briefing 2026-12-03 | "outros arquivos temp e cache dos projetos e do windows" | Cobrir temp e caches de projetos e do Windows | required |
| PROM-007 | conversa @briefing 2026-12-03 | "tudo o que faz com que gere arquivos inúteis no windows que fica ocupando espaço à toa" | Catálogo amplo de fontes de lixo, não só as citadas | required |
| PROM-008 | conversa @briefing 2026-12-03 | "fazer limpeza para liberar espaço" | Executar a limpeza, e não só relatar | required |
| PROM-009 | conversa @briefing 2026-12-03 | "usar claude code ou codex por baixo para ficar inteligente esta funcionalidade" | Usar Claude Code ou Codex na análise; por D-01, como revisor de candidatos | required |
| PROM-010 | conversa @briefing 2026-12-03 | "nunca apagar sozinho, sempre com a confirmação do usuário" | Nenhuma remoção sem confirmação explícita | required |
| PROM-011 | conversa @setup 2026-12-03 | "aplicação instalável, inicialmente … para meu windows" | Instalador Windows para uso pessoal | required |
| PROM-012 | declaracao do usuario em manifest.json | `description`: "ou como configurado" | Limite configurável pelo usuário | required |

## Open questions

7. [research-able] **Docker:** procedimento oficial e seguro para (a) compactar `docker_data.vhdx` no Windows 11 Pro (`Optimize-VHD`, `diskpart compact vdisk` ou disco esparso) e (b) mudar a "Disk image location" para o `D:` sem perder volumes. Dono: @product, antes dos critérios de aceite da compactação (F6).
8. [research-able] **Windows:** quais limpezas oficiais usar (`DISM /StartComponentCleanup`, `cleanmgr /sagerun`, Storage Sense) em vez de exclusão direta, e se valem a pena aqui (hoje as pastas do sistema somam < 10 MB).
10. [testable] **Desempenho e custo:** tempo de varredura de `C:\dev` em Rust (meta: menos de 60 s, incremental) e tokens por análise de IA com metadados agrupados.
14. [out-of-scope] Distribuição para outras pessoas, assinatura de código, atualização automática e multiusuário: fora do escopo inicial (uso pessoal).
15. [out-of-scope] Limpeza automática sem confirmação, mesmo agendada: contradiz PROM-010.
16. [research-able] **Catálogo ampliado (nota do dono na F9):** pesquisar os locais onde o Windows 11 e as ferramentas de dev costumam acumular lixo (WSL, Docker, `AppData\Local`/`Roaming`: caches de apps, logs, crash dumps) e transformar o resultado em regras com detecção e categoria. Dono: @product, com fontes citadas, antes de fechar o catálogo no PRD.

### Resolvidas na rodada 1 de refinamento (2026-12-03)

- Pergunta 1, escopo da varredura (F9): `C:\dev\**` mais os locais do catálogo, com raízes extras configuráveis. O catálogo será ampliado por pesquisa (pergunta 16).
- Pergunta 2, provedor de IA (F1): seletor, com Claude Code como padrão e fallback encadeado (Codex, depois só regras).
- Perguntas 3 e 4, padrões (F10): aviso 15 GB, crítico 5 GB, leitura a cada 60 s, quarentena em `D:\CleanDev\quarantine` com 7 dias de retenção; sem o `D:`, itens incertos são pulados.
- Pergunta 5, autoridade da categoria (F11): a regra define a categoria; a IA só rebaixa.
- Pergunta 6, elevação (F11): UAC sob demanda; o app roda sem admin.
- Pergunta 9, regras próprias (F2): ficam para a V2; o MVP usa o catálogo embutido, mais "ignorar sempre" e caminhos protegidos.
- Pergunta 11, lixo gerado pela IA (F7): `claude -p --no-session-persistence` e `codex exec --ephemeral`.
- Pergunta 12, sessões das CLIs de IA (F8): transcrições com mais de 30 dias vão para a quarentena; `memory/`, config e credenciais ficam protegidos.
- Pergunta 13, projeto ativo (F11): commit ou modificação nos últimos 14 dias; nunca vem pré-selecionado.
- Momento da IA (F3): automática ao cruzar o aviso, uma chamada por cruzamento.
- Identidade visual (F15): consolidar a partir do protótipo aceito, com referência no Design-DNA v1 "Tinta & Ouro" do dono.

## Additional files

- `solution-options.md`: quatro formatos de solução (A a D), comparação e recomendação.
- `expansion-scout.md`: mapa de possibilidades, mapa operacional, forma provável do MVP e buckets.
