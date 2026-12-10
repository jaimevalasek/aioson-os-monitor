---
feature: c-drive-space-guard
classification: MEDIUM
feature_completeness: required
product_scope: approved
prd_ready: approved
sheldon_review: approved
prototype: .aioson/briefings/c-drive-space-guard/prototype.html
prototype_status: current
prototype_feature: c-drive-space-guard
identity: .aioson/briefings/c-drive-space-guard/identity.md
identity_status: current
---

# PRD: Guardião de espaço do C: (Aioson OS Monitor)

## Vision

O Aioson OS Monitor (nome anterior: Clean Dev) mede o espaço livre do `C:` de um desenvolvedor Windows e, antes que o disco trave um build, entrega uma lista do lixo que o próprio fluxo de dev gerou (build do Cargo, `node_modules`, disco do Docker, caches de ferramentas, sessões das CLIs de IA, temp). Cada item da lista tem origem, regra, explicação e custo de regenerar. O app só remove o que o usuário confirmou num lote. Um scanner por regras encontra os itens, o Claude Code ou o Codex revisa e explica, e quem executa é o app.

## Problem and users

- **Ator:** o dono, desenvolvedor solo no Windows 11 Pro, com Rust/Tauri, monorepos Node/pnpm (cerca de 73 `node_modules` em `C:\dev`), Docker Desktop, WSL, Playwright e as CLIs Claude Code e Codex. Uso pessoal, um usuário, sem contas.
- **Situação que dispara:** o `C:` (464 GB) perde espaço sem aviso. Em 2026-12-03 tinha 40,1 GB livres. O maior ocupante é o `docker_data.vhdx` (118,33 GB), invisível no Explorer, que não encolhe depois do `docker system prune`. O dono descobre o problema quando um build ou um container falha.
- **Contorno atual:** caçar pastas na mão, apagar sem saber o custo de regenerar e mover coisas para o `D:` manualmente (já fez isso com as distros WSL).
- **Custo de não agir:** builds e containers falham, o Windows fica instável abaixo de poucos GB e a faxina manual se repete. O lixo regenerável e o que é valioso ficam misturados na mesma árvore (`target` de 19,6 GB ao lado de `release-artifacts` de 3,5 GB, transcrições antigas ao lado da pasta `memory/` do Claude Code).
- **Progresso desejado:** ser avisado com folga, receber uma lista explicada e recuperar dezenas de GB em poucos minutos de interação, sem apagar nada que precise.

### Formas comparadas antes de fechar o escopo

- **Nada muda (faxina manual):** descartada pelo próprio pedido; custa tempo recorrente e arrisca apagar o que não devia.
- **Só regras, sem IA (Opção C):** lista determinística, mas não atende PROM-009; fica como fallback embutido.
- **Regras + IA revisora + fila de confirmação (Opção A):** escolhida (D-01). A IA explica um conjunto fechado pelas regras e nunca escolhe o que apagar; o pior caso, sem IA, ainda entrega a lista por regras.
- **IA investigadora livre (Opção B):** acha lixo desconhecido, mas varia por execução, expõe mais caminhos e gasta cota imprevisível na hora crítica; V2.
- **Prevenção estrutural (Opção D):** entra só para o Docker (guia de mudança para o `D:`, 118 GB de uma vez); o resto fica para a V2.

## Feature Capability Map

| CAP | Promised outcome | Actor / trigger | Scope decision | Rationale |
|---|---|---|---|---|
| CAP-monitor | O app fica na bandeja, lê o espaço livre do `C:` em intervalo fixo, mostra o estado (saudável, aviso, crítico) e notifica no crítico | App instalado; leitura periódica | required | PROM-001, PROM-002; D-04 e F10 fixam os limites padrão de 15 GB e 5 GB |
| CAP-dashboard | O Painel abre com a Régua do C: e widgets que levam direto à decisão (lista pronta, Docker, maiores fontes, quarentena, última limpeza) | Usuário abre o app | required | O protótipo aprovado abre nessa tela; a regra de home com widgets de decisão se aplica |
| CAP-scan | Um scanner por regras encontra candidatos em `C:\dev\**`, nos locais do catálogo e nas raízes extras, com caminho, tamanho, idade, regra, categoria e sinal de projeto ativo | Cruzamento do aviso ou "Analisar agora" | required | PROM-003, PROM-004, PROM-006, PROM-007; F9 e a nota do dono pedem catálogo ampliado por pesquisa |
| CAP-ai-review | Claude Code ou Codex revisa os metadados dos candidatos e devolve risco, explicação, custo de regenerar e recomendação, sem poder promover exclusão | Fim da varredura | required | PROM-009; D-01, F1, F3, F7, F11, F12, F13 |
| CAP-review | A fila de revisão mostra o total recuperável, permite filtrar, marcar, ignorar e confirmar o lote num modal que separa "apagar de vez" de "quarentena" | Usuário na tela Revisão | required | PROM-010; Tema 4 |
| CAP-execution | O app executa só o lote confirmado: revalida cada item, apaga o regenerável, move o incerto para a quarentena, trata falhas por item, cancelamento e interrupção, e registra o histórico | Confirmação do lote | required | PROM-008; D-02, F4, F5 |
| CAP-quarantine | A quarentena no `D:` lista os itens incertos movidos, permite restaurar ou apagar agora e expira após a retenção autorizada no lote | Usuário na tela Quarentena; fim da retenção | required | PROM-008, PROM-010; D-02, F10, REVIEW-REF2-001 |
| CAP-docker | O app mostra o disco virtual do Docker e conduz prune, parada confirmada, compactação sob elevação e reinício; também guia a mudança do disco para o `D:` | Usuário na tela Docker | required | PROM-004, PROM-005; D-03, F6; procedimento da pergunta 7 pesquisado |
| CAP-settings | O usuário ajusta limites, leitura, provedor de IA, raízes, caminhos protegidos, quarentena, janela de projeto ativo, início com o Windows e tema, com máscara e validação | Usuário em Configurações | required | PROM-012; F1, F2, F10 |
| CAP-install | O app instala no Windows, pode iniciar com o sistema minimizado na bandeja e roda sem privilégio de administrador | Instalação e login do Windows | required | PROM-011; Tema 7; F11 |

## Source Coverage

| Promise | Product decision | CAP / AC | Evidence / rationale |
|---|---|---|---|
| PROM-001 | required | CAP-monitor, CAP-install / AC-01, AC-04, AC-05, AC-48 | Conversa do `@briefing` 2026-12-03: "fique monitorando isso". App de bandeja com leitura periódica. |
| PROM-002 | required | CAP-monitor, CAP-scan, CAP-ai-review / AC-01, AC-02, AC-03 | "quando o disco C: ficar abaixo de 5GB ele começa analisar". Mantido o crítico de 5 GB e acrescentado o aviso de 15 GB, que dispara a análise automática (D-04, F3, F10). |
| PROM-003 | required | CAP-scan / AC-08, AC-09 | Regras `cargo-target`, `node-modules` e `build-outputs` sobre `C:\dev\**`, cobrindo `aioson-play` e `aioson-play-online`. |
| PROM-004 | required | CAP-docker, CAP-scan / AC-38, AC-09 | Hoje só a distro `docker-desktop` continua no `C:` (registro `Lxss`, medição de 2026-12-03); o fluxo do Docker trata esse disco, a tela Docker sinaliza qualquer distro que volte ao `C:` e a regra `vscode-remote-wsl-server-tarballs` cobre o lixo do VS Code para WSL. |
| PROM-005 | required | CAP-docker / AC-38, AC-39, AC-40, AC-41, AC-42, AC-43 | D-03: prune e compactação como limpeza, e guia para mover o disco para o `D:`. Procedimento citado da pesquisa da pergunta 7. |
| PROM-006 | required | CAP-scan / AC-09 | Regras `user-temp`, `windows-temp`, caches de ferramentas e do Windows do catálogo do MVP. |
| PROM-007 | required | CAP-scan / AC-09 | Catálogo ampliado por pesquisa com fontes citadas (nota do dono na F9, pergunta 16). |
| PROM-008 | required | CAP-execution, CAP-quarantine / AC-25, AC-26, AC-31, AC-32 | O app executa o lote confirmado e mostra o espaço liberado de fato. |
| PROM-009 | required | CAP-ai-review / AC-15, AC-16, AC-17, AC-18, AC-19 | D-01: IA como revisora de candidatos, com Claude Code padrão e fallback para Codex e só regras (F1). |
| PROM-010 | required | CAP-review, CAP-execution, CAP-quarantine / AC-23, AC-24, AC-35 | Nada sai sem a confirmação do lote; a expiração da quarentena é autorizada nessa mesma confirmação (REVIEW-REF2-001). |
| PROM-011 | required | CAP-install / AC-48, AC-49 | Conversa do `@setup` 2026-12-03: instalador Windows para uso pessoal. |
| PROM-012 | required | CAP-settings / AC-44, AC-45 | `manifest.json`: "ou como configurado". Limites e demais padrões configuráveis. |

### Decisões aprovadas da revisão (rodada 1)

Autoridade verificada: `refinement-report.md` com `Status: applied` e `Approved review authority: binding`; `refinement-feedback.applied-round1.json` com `briefing_slug`, `round: 1` e `source_hash` iguais aos do relatório; `applied_hash` igual ao hash aprovado do briefing (`4111bccb…`). As 15 decisões estão `accepted`:

F1 `provider-selector-claude-default` → AC-17, AC-44 · F2 `rules-builtin-plus-ignore` → AC-09, AC-22 · F3 `ai-auto-on-warning` → AC-03 · F4 revalidação → AC-26 · F5 quarentena, cancelar e retomar → AC-28, AC-31, AC-32 · F6 Docker em etapas → AC-39 a AC-42 · F7 IA sem sessão → AC-16 · F8 `sessions-quarantine-30d` → AC-09 · F9 `scope-dev-plus-catalog` com pesquisa → AC-08, AC-09 · F10 padrões (15 GB, 5 GB, 60 s, `D:\CleanDev\quarantine`, 7 dias) → AC-01, AC-29, AC-44 · F11 categoria pela regra, sem admin, projeto ativo de 14 dias → AC-11, AC-18, AC-50 · F12 IA depois da lista, timeout de 120 s → AC-17 · F13 `regen-cost-in-ai-schema` → AC-15, AC-19 · F14 `growth-diagnostic-later` → fora do MVP (V1) · F15 `identity-intent` com o Design-DNA do dono → Visual identity.

## Current System Fit

Repositório greenfield (inspeção de 2026-12-04): a raiz tem só configuração do AIOSON, `AGENTS.md`, `CLAUDE.md`, `OPENCODE.md` e `manifest.json`; não há `src-tauri/`, `src/`, `package.json` nem `Cargo.toml`, e `framework_installed: false`. Nenhuma capacidade tem comportamento existente para reaproveitar.

| CAP | Existing behavior / evidence | Fit decision | Required product delta |
|---|---|---|---|
| CAP-monitor | Sem código de app; `.aioson/context/project.context.md` registra `framework_installed: false` e o scaffold Tauri ainda não foi criado | new | Criar a leitura periódica do espaço livre, os três estados, o ícone da bandeja e a notificação nativa |
| CAP-dashboard | Sem interface existente; o único artefato visual é `.aioson/briefings/c-drive-space-guard/prototype.html` (mock, contrato aprovado) | new | Criar o Painel com a Régua do C: e os seis widgets alimentados por dados reais |
| CAP-scan | Nenhum scanner no repositório (`.aioson/context/project.context.md`: sem código-fonte) | new | Criar o catálogo de regras embutido, a varredura e o sinal de projeto ativo |
| CAP-ai-review | Nenhuma integração com CLIs no repositório (`.aioson/context/project.context.md`: sem código); Claude Code 2.1.322 e Codex 0.173.0 existem na máquina, fora do repositório | new | Criar a chamada headless com schema, fallback e timeout |
| CAP-review | Sem interface; comportamento de referência só em `.aioson/briefings/c-drive-space-guard/prototype.html` | new | Criar a fila de revisão, a seleção, a projeção e o modal de confirmação |
| CAP-execution | Nenhum executor de limpeza no repositório (`.aioson/context/project.context.md`) | new | Criar a execução do lote com revalidação, quarentena, falhas por item, cancelamento, retomada e histórico |
| CAP-quarantine | Nenhum armazenamento de quarentena no repositório (`.aioson/context/project.context.md`: sem código); `D:\CleanDev` ainda não existe | new | Criar o índice da quarentena, restaurar, apagar agora e expiração |
| CAP-docker | Nenhuma integração com Docker no repositório (`.aioson/context/project.context.md`: sem código) | new | Criar a leitura do disco do Docker, as quatro etapas e o guia de mudança para o `D:` |
| CAP-settings | Nenhuma configuração persistida; `.aioson/context/project.context.md` prevê config local em arquivo | new | Criar a tela e o arquivo de configurações em `%APPDATA%` com validação |
| CAP-install | Sem bundler configurado; `.aioson/context/project.context.md` prevê o bundler do Tauri (MSI ou NSIS) | new | Gerar o instalador, o início com o Windows e a execução sem admin |

## MVP scope

1. App de bandeja com leitura do espaço livre do `C:` a cada 60 s, estados saudável, aviso (abaixo de 15 GB) e crítico (abaixo de 5 GB), e notificação nativa no crítico.
2. Análise automática uma vez por cruzamento do aviso, mais o botão "Analisar agora".
3. Painel com a Régua do C: como widget dominante e cinco widgets de decisão:

| Widget | Decisão que serve | Leva a |
|---|---|---|
| Régua do C: | Quanto falta para o aviso e o crítico, e quanto a seleção atual devolve | Revisão |
| Lista pronta | Há algo para revisar agora, com quantos itens e GB | Revisão |
| Docker | Vale rodar o fluxo do Docker ou mover o disco | Docker |
| Maiores fontes no C: | Qual fonte atacar primeiro | Revisão filtrada pela fonte |
| Quarentena | Há algo para restaurar antes de expirar | Quarentena |
| Última limpeza | Quanto a última limpeza devolveu e quando | Histórico |
4. Scanner com o catálogo de regras do MVP (seção "Catálogo de regras do MVP"), escopo `C:\dev\**` mais os locais do catálogo e raízes extras configuráveis.
5. Revisão por IA com Claude Code (padrão), Codex ou sem IA, só com metadados, sem persistir sessão, resposta validada por schema e timeout de 120 s.
6. Fila de revisão com filtros, busca, seleção, "ignorar", "ignorar sempre", projeção na régua e modal de confirmação do lote.
7. Execução do lote com revalidação, exclusão do regenerável (comando oficial da ferramenta quando existir), quarentena do incerto no `D:` com copiar, verificar e apagar a origem, falhas por item, cancelamento, retomada após interrupção e histórico com log de auditoria.
8. Quarentena com restaurar, apagar agora e expiração em 7 dias.
9. Fluxo do Docker em quatro etapas e guia para mover o disco para o `D:`.
10. Configurações com máscara e validação; tema tinta ou porcelana; tour de primeira abertura.
11. Instalador Windows, início opcional com o Windows e execução sem admin.

### Catálogo de regras do MVP

A regra define a categoria (RULE-02). "Regenerável" é apagado de vez após a confirmação; "incerto" vai para a quarentena; "protegido" nunca pode ser selecionado; "operação especial" segue um fluxo próprio. Quando a ferramenta tem comando oficial, o app usa o comando (RULE-10).

| Regra | Detecção | Categoria | Como limpa | Origem |
|---|---|---|---|---|
| `cargo-target` | pasta `target` com `CACHEDIR.TAG` e `Cargo.toml` no pai | regenerável | apaga a pasta | briefing, medido 19,57 GB |
| `node-modules` | `node_modules` com `package.json` no pai | regenerável | apaga a pasta (links e junções nunca seguidos, RULE-11) | briefing, 73 pastas |
| `build-outputs` | `dist`, `coverage`, `test-results` dentro de projeto com manifesto | regenerável | apaga a pasta | briefing |
| `pnpm-store` | `%LOCALAPPDATA%\pnpm\store` | regenerável | `pnpm store prune` | briefing, 7,54 GB |
| `playwright-browsers` | versões antigas em `%LOCALAPPDATA%\ms-playwright` | regenerável | apaga as versões não usadas | briefing, 2,49 GB |
| `cargo-registry` | `%USERPROFILE%\.cargo\registry\cache` e `src` | regenerável | apaga `cache` e `src` | briefing, 1,86 GB |
| `user-temp` | itens de `%LOCALAPPDATA%\Temp` com mais de 7 dias | regenerável | apaga os itens; arquivos em uso falham por item | briefing, 1,32 GB |
| `windows-temp` | `C:\Windows\Temp` e `SoftwareDistribution\Download` | regenerável | apaga sob elevação UAC | briefing |
| `rustup-old-toolchains` | toolchains não referenciadas por nenhum `rust-toolchain` de projeto nem pela padrão | incerto | quarentena | briefing |
| `codex-sessions` | `%USERPROFILE%\.codex\sessions` com mais de 30 dias | incerto | quarentena | F8, 5,65 GB |
| `claude-transcripts` | transcrições em `%USERPROFILE%\.claude\projects` com mais de 30 dias, sem `memory/` | incerto | quarentena | F8, 4,47 GB |
| `stray-path-dirs` | pastas `C:` ou `Program Files` aninhadas dentro de projetos | incerto | quarentena | briefing |
| `release-artifacts` | `release-artifacts` em projetos | protegido | nunca sai | briefing, 3,54 GB |
| `docker-prune` | build cache e imagens órfãs; opcionais: imagens sem uso, containers parados, volumes anônimos | operação especial | comandos do `docker` (CAP-docker) | D-03, pergunta 7 |
| `docker-vhdx-compact` | `docker_data.vhdx` maior que o uso real, achado pelo `CustomWslDistroDir` de `%APPDATA%\Docker\settings-store.json` ou pelo `BasePath` da distro `docker-desktop` no registro `Lxss` | operação especial | compactação (CAP-docker) | D-03, pergunta 7 |
| `browser-disk-caches` | `Cache`, `Code Cache`, `GPUCache` dos perfis de Chrome, Edge, Brave e Opera, e `cache2` do Firefox | regenerável | apaga as subpastas de cache; navegador aberto faz o item falhar | pesquisa, 2,78 GB |
| `vscode-family-caches` | caches Chromium, `CachedData`, `CachedExtensionVSIXs`, `logs` e `Crashpad` de Code, Cursor, Antigravity e Windsurf; nunca `User\History`, `globalStorage` ou `Backups` | regenerável | apaga as subpastas | pesquisa, 1,50 GB |
| `electron-updater-pending` | `%LOCALAPPDATA%\*-updater\installer.exe` e `pending\` | regenerável | apaga | pesquisa, 1,37 GB |
| `vscode-remote-wsl-server-tarballs` | tarballs do VS Code Server para WSL, menos o mais recente | regenerável | apaga | pesquisa, 1,32 GB |
| `tauri-webview2-caches` | `EBWebView\*\{Cache,Code Cache,GPUCache}` de apps em `%LOCALAPPDATA%` | regenerável | apaga as subpastas | pesquisa, 0,81 GB |
| `squirrel-temp` | `%LOCALAPPDATA%\SquirrelTemp` | regenerável | apaga | pesquisa, 0,41 GB |
| `codex-aux` | `.codex\{.tmp,tmp,cache,log}` e logs do sandbox; nunca `sessions`, `memories`, `generated_images`, `*.sqlite` ou `auth.json` | regenerável | apaga | pesquisa, 0,31 GB |
| `package-manager-caches` | caches de npm, yarn, pip, uv, NuGet, Go e Composer, no caminho informado por cada ferramenta | regenerável | comando da ferramenta (`npm cache clean --force`, `yarn cache clean`, `pip cache purge`, `uv cache prune`, `dotnet nuget locals all --clear`, `go clean -cache -modcache`, `composer clear-cache`) | pesquisa |
| `dev-download-caches` | `node-gyp\Cache`, `.pkg-cache`, `electron\Cache`, `ms-playwright-go`, `.cache\selenium`, `.wdm` | regenerável | apaga | pesquisa, 0,7 GB |
| `windows-crash-dumps` | `%LOCALAPPDATA%\CrashDumps` | regenerável | apaga | pesquisa |
| `cli-agent-old-versions` | versões de `cursor-agent` e releases de `.codex\packages` que não são as ativas | incerto | quarentena | pesquisa, 1,77 GB |
| `jetbrains-system-dirs` | `{caches,index,log}` em `%LOCALAPPDATA%\JetBrains\<Produto><versão>` | incerto | quarentena | pesquisa, 1,40 GB |
| `user-root-temp-dirs` | `C:\tmp`, `C:\temp`, `C:\OneDriveTemp` | incerto | quarentena | pesquisa, 0,68 GB |
| `vscode-extension-old-versions` | pastas de extensão que não são a versão mais recente | incerto | quarentena | pesquisa, 0,45 GB |
| `huggingface-cache` | `%USERPROFILE%\.cache\huggingface` ou `HF_HOME` | incerto | quarentena | pesquisa, 0,41 GB |

Fonte das regras marcadas "pesquisa": `researchs/windows-dev-junk-catalog-2026/summary.md` (medição só leitura nesta máquina e documentação das ferramentas, 2026-12-04).

Ficam fora do catálogo do MVP: estado de outras CLIs de IA (`.qwen`, `.grok`, `.kimi`, `.gemini`) até mapear o conteúdo de cada uma; instalações Squirrel órfãs e versões anteriores, que pedem desinstalação pelo Windows; auxiliares do Claude Code (`file-history`, `shell-snapshots`), Gradle (se autolimpa), caches de shader, miniaturas, Telegram e Lixeira, todos pequenos aqui. As limpezas oficiais do Windows (DISM `/StartComponentCleanup`, `cleanmgr /sagerun`, `Delete-DeliveryOptimizationCache`) exigem admin, rendem pouco nesta máquina e o Windows já roda a limpeza de componentes sozinho; ficam para a V1 (pergunta 8). Nunca entram: `WinSxS`, `C:\Windows\Installer`, `Package Cache`, `LocalCache` de apps MSIX e arquivos de discos WSL manipulados por ferramentas do Windows.

### Docker: procedimento pesquisado (pergunta 7)

Fonte: `researchs/docker-desktop-vhdx-reclaim-2026/summary.md` (documentação do Docker e da Microsoft, 2026-12-04). O Docker Desktop desligou a compactação automática do disco WSL na 4.59.0 e não a religou até a 4.101.0; a máquina do dono roda a 4.88.1, então o app conduz a compactação. As quatro etapas (prune, parada confirmada, compactação sob UAC, reinício) e as precauções estão nas AC-38 a AC-42.

- **Guia de mudança para o `D:`**, só texto: atualizar o Docker Desktop para a 4.98.0 ou mais nova (versões anteriores têm bugs que podem apagar o disco numa mudança interrompida), compactar antes, fazer backup dos volumes nomeados e mudar "Disk image location" em Settings > Resources > Advanced para uma pasta no `D:` fora da instalação do Docker. Nunca mover o arquivo à mão.

Fica fora do MVP: VHD esparso (experimental no WSL, com risco de corrupção registrado), compactação agendada, mudança automática de local e "Clean up data".

## Out of scope

- Regras de limpeza criadas pelo usuário (V2, F2). O MVP tem o catálogo embutido, "ignorar sempre" e caminhos protegidos.
- Diagnóstico de "quem encheu o C:" com crescimento por fonte (V1, F14).
- IA investigadora livre (Opção B, V2).
- Aplicar prevenções automaticamente, como `CARGO_TARGET_DIR` no `D:` ou mover caches de pacote (V2). O MVP só guia a mudança do disco do Docker.
- Limpeza automática sem confirmação, mesmo agendada (pergunta 15): contradiz PROM-010.
- Distribuição para outras pessoas, assinatura de código, atualização automática e multiusuário (pergunta 14).
- Limpar dentro das distros WSL que já estão no `D:`. Elas aparecem só como informação.
- Ler o conteúdo de arquivos para a IA. Só metadados saem da máquina.

## User flows

1. **Aviso automático.** O espaço livre cai abaixo de 15 GB. O ícone da bandeja muda para aviso e a varredura roda em segundo plano. A lista por regras fica pronta e as explicações da IA chegam depois. O widget "Lista pronta" mostra itens e GB recuperáveis. O usuário abre a Revisão, ajusta a seleção, clica em "Revisar e confirmar", lê o modal e clica em "Limpar X GB". A tela de execução mostra o progresso por item e termina com o espaço liberado de fato e o que foi para a quarentena. Falha: a IA não responde em 120 s e a lista segue com o aviso "Revisão por IA indisponível".
2. **Crítico.** O espaço cai abaixo de 5 GB. Chega a notificação do Windows com "Revisar" e "Depois". "Revisar" abre a lista já pronta; "Depois" só fecha a notificação.
3. **Análise manual.** "Analisar agora" no Painel ou na bandeja mostra o estado varrendo e depois a lista. Sem nada a limpar, o estado vazio mostra "Nada a limpar" com o espaço atual.
4. **Lote com problemas.** Um item ficou ativo depois da varredura e é pulado com o motivo. Um arquivo em uso falha só naquele item. O `D:` não está disponível e os itens incertos são pulados, nunca apagados. O usuário cancela e o app para depois do item atual. Se o app fechar no meio, ao reabrir ele mostra o lote interrompido e o estado de cada item.
5. **Docker.** O usuário abre a tela Docker, vê o disco virtual e o uso real, roda o prune e vê que o `C:` ainda não mudou. Confirma a parada vendo os containers em execução, compacta sob UAC (se recusar, vê o erro e pode tentar de novo) e escolhe reiniciar o Docker. O guia mostra como mover o disco para o `D:`.
6. **Quarentena.** O usuário restaura um item para o caminho original ou apaga agora. Ao fim de 7 dias, os itens expiram, como o modal do lote informou.
7. **Configurações.** O usuário muda um limite; um valor inválido mostra erro no campo; salvar mostra "Configurações salvas." e o novo valor vale sem reiniciar.
8. **Primeira abertura.** Um tour de 5 passos explica a régua, as fontes, a IA, a confirmação e o Docker; o botão de ajuda reabre o tour.

## Success metrics

| Resultado | Meta | Como medir | Janela |
|---|---|---|---|
| Disco cheio sem aviso | 0 episódios | Histórico de leituras do app e relato do dono | 30 dias após a instalação |
| Recuperar espaço com pouca interação | 20 GB ou mais em menos de 5 min, da abertura da Revisão ao fim do lote (hipótese a validar) | Medição do QA na máquina do dono | Primeira limpeza real |
| Itens protegidos perdidos | 0 | Log de auditoria comparado com a lista de protegidos | Contínuo |
| Causa raiz do Docker | `C:\WSL\DockerDesktopData\disk` ausente ou abaixo de 1 GB depois do guia | Leitura do app na tela Docker | Depois de seguir o guia |
| Varredura de `C:\dev` | menos de 60 s com cache entre varreduras (meta proposta, pergunta 10) | Tempo medido pelo QA | Segunda varredura em diante |
| Custo da IA | linha de base registrada (tokens por análise com metadados agrupados) | Saída da CLI registrada no log | Primeiras análises |

## Prototype contract

- status: current
- feature: c-drive-space-guard
- prototype: .aioson/briefings/c-drive-space-guard/prototype.html
- manifest: .aioson/briefings/c-drive-space-guard/prototype-manifest.md
- identity: .aioson/briefings/c-drive-space-guard/identity.md
- aprovado pelo dono com `aioson briefing:approve` em 2026-12-04; o protótipo está congelado como contrato visual e de interação.
- binding interactions: `scan-now`, `select-candidate`, `select-recommended`, `open-item-detail`, `filter-category`, `search-path`, `filter-source-from-home`, `ignore-once`, `ignore-always`, `confirm-batch`, `cancel-confirm`, `run-batch`, `cancel-batch`, `batch-recovered`, `docker-prune`, `docker-stop-confirm`, `docker-compact-uac`, `docker-restart`, `docker-move-guide`, `quarantine-restore`, `quarantine-purge`, `history-expand`, `settings-validate`, `settings-save`, `provider-select`, `protect-path-add`, `protect-path-remove`, `scan-root-add`, `tray-popover`, `windows-toast`, `theme-toggle`, `tour`.
- binding states (matriz do manifesto): painel; revisão populada, varrendo, IA analisando, vazia e com IA indisponível; execução concluída, parcial e recuperada; Docker com elevação recusada; quarentena populada, vazia e com `D:` indisponível; histórico; configurações inválidas; bandeja no crítico.
- O protótipo é mock: números, tempos e o fluxo do Docker são simulados. Ele prova layout, interações e estados, nunca integração com disco, Docker, WSL ou CLIs.
- approved deviations: ver a lista abaixo.

Desvios aprovados em relação ao protótipo:

1. **Catálogo ampliado.** O protótipo mostra 15 candidatos de exemplo. O MVP tem as regras adicionais da pesquisa da pergunta 16 (seção "Catálogo de regras do MVP"). Motivo: nota do dono na F9. A tela não muda; só aparecem mais regras na lista.
2. **Distros WSL na tela Docker.** O protótipo não lista distros WSL porque hoje só o `docker-desktop` está no `C:`. O MVP lista as distros e o local de cada disco na tela Docker; uma distro no `C:` ganha um aviso e o guia de mudança para o `D:`. Nada é movido pelo app. Motivo: PROM-004.
3. **Padrões do prune do Docker.** O protótipo marca containers parados por padrão e mostra uma só linha de imagens. O MVP deixa containers parados desmarcados e separa imagens órfãs (marcadas) de todas as imagens sem uso (desmarcadas). Motivo: a documentação do Docker indica que `container prune` apaga a camada gravável dos containers e que `image prune -a` obriga a baixar tudo de novo (pesquisa da pergunta 7).
4. **Aviso de versão no guia do Docker.** O guia passa a exigir o Docker Desktop 4.98.0 ou mais novo antes de mover o disco. Motivo: bugs corrigidos entre a 4.91.0 e a 4.98.0 podiam apagar ou falhar a cópia do disco.
5. **Proteções embutidas sem "Remover".** O protótipo mostra "Remover" também nas proteções embutidas. O MVP só permite remover caminhos do usuário. Motivo: RULE-04 (as embutidas guardam `memory/`, credenciais e possíveis cópias únicas).
6. **Nome do produto.** O protótipo mostra "Clean Dev" na marca, nos títulos das janelas e nos textos. O app se chama "Aioson OS Monitor" em toda a interface, no instalador e na entrada do início com o Windows. Os caminhos e identificadores já gravados ficam: `%APPDATA%\com.cleandev.app` e o padrão `D:\CleanDev\quarantine`, para que configurações, histórico e quarentena continuem onde estão. Motivo: renomeação feita pelo dono em 2026-12-06 (`project.context.md`).

## Visual identity

- identity: .aioson/briefings/c-drive-space-guard/identity.md (`identity_status: current`, `source: references`).
- O registro vem do Design-DNA v1 "Tinta & Ouro" do dono, com o Zinco como metal do produto. Ele restringe: tinta quente como fundo e porcelana no tema claro; ouro só no gate de confirmação do lote; Zinco para navegação ativa, foco, progresso de varredura e projeção na régua; Pátina para saudável, Cobre para aviso, Perigo para crítico; Inter para estrutura, JetBrains Mono para caminhos, tamanhos e IDs, Georgia itálico só para a frase de intenção no gate; profundidade só por bordas; contraste mínimo de 4,5:1 nos dois temas.
- Anti-objetivos: nada de visual de "otimizador milagroso" (velocímetro, nota de saúde, foguete, "turbo"); nada de botão único "Limpar tudo" sem revisão; nenhum azul estrutural.
- Os padrões de componente provados no protótipo não foram consolidados no `identity.md`: o dono aprovou o briefing sem pedir a consolidação. A composição segue o protótipo aprovado, que é o contrato de layout.

## Business Rules

| Rule | Statement | Kind | Applies to | Source |
|---|---|---|---|---|
| RULE-01 | Nenhum dado (arquivo, pasta, imagem, container, volume ou cache) sai sem confirmação explícita num modal do app: o lote, "Apagar agora" na quarentena ou as etapas do Docker; a única remoção sem novo clique é a expiração da quarentena, declarada na confirmação do lote | invariant | feature-wide | PROM-010, REVIEW-REF2-001 |
| RULE-02 | A regra do catálogo define a categoria do item; a IA pode rebaixar (apagar para quarentena, quarentena para manter) e nunca promover nem executar | invariant | CAP-ai-review, CAP-scan | F11 |
| RULE-03 | Projeto ativo é o que tem commit ou arquivo modificado nos últimos 14 dias (configurável); item de projeto ativo nunca vem pré-selecionado | rule | CAP-scan, CAP-review | F11 |
| RULE-04 | Caminhos protegidos nunca podem ser marcados nem removidos: `memory/` do Claude Code, credenciais e configs das CLIs (`auth.json`, `config.toml`, `settings.json`), `*.sqlite` em uso, `release-artifacts`, `.git` e os caminhos do usuário; uma pasta candidata que contém um caminho protegido também fica protegida ("contém …"); as proteções embutidas não podem ser removidas | invariant | CAP-scan, CAP-review, CAP-execution, CAP-settings | Tema 5 |
| RULE-05 | O lote age só sobre as entradas listadas na varredura e mostradas no modal; imediatamente antes de cada item, o app confere que ele existe, que a regra ainda casa, que não ficou protegido, que o projeto não passou de inativo para ativo e que a pasta não mudou desde a varredura; se falhar, o item é pulado com o motivo | rule | CAP-execution | F4 |
| RULE-06 | A quarentena copia, verifica e só então apaga a origem; se apagar a origem falhar no meio, o app devolve à origem o que já apagou a partir da cópia conferida; sem o `D:` disponível, itens incertos são pulados e nunca apagados de vez; item com falha nunca expira | invariant | CAP-execution, CAP-quarantine | F5, F10 |
| RULE-07 | Toda chamada de IA envia só metadados, roda sem persistir sessão (`--no-session-persistence` ou `--ephemeral`) e sem conseguir ler arquivos: pasta de trabalho vazia, sem ferramentas, hooks nem servidores MCP; resposta que registre chamada de ferramenta é descartada | rule | CAP-ai-review | F7, risco 5 |
| RULE-08 | Conta como cruzamento a leitura abaixo do aviso depois de uma leitura acima de aviso + 1 GB, a primeira leitura após iniciar o app e a primeira após salvar novos limites; cada cruzamento dispara no máximo uma análise automática, e duas análises automáticas ficam a pelo menos 6 h uma da outra, exceto ao entrar no crítico com a lista mais velha que 1 h; a notificação de crítico sai uma vez por cruzamento | rule | CAP-monitor | F3, Tema 1, risco 6 |
| RULE-09 | O app roda sem privilégio de administrador; a elevação UAC é pedida só para `C:\Windows\Temp`, `SoftwareDistribution\Download` e a compactação do disco do Docker | rule | CAP-install, CAP-execution, CAP-docker | F11 |
| RULE-10 | Quando a ferramenta tem comando oficial de limpeza, o app usa o comando em vez de apagar a pasta | rule | CAP-execution, CAP-docker | risco 9 |
| RULE-11 | Links simbólicos e junções nunca são percorridos na medição nem seguidos na exclusão; o app remove o link, nunca o alvo | invariant | CAP-scan, CAP-execution | Tema 5; `node_modules` do pnpm usa junções para o store |
| RULE-12 | O limite crítico é menor que o de aviso; tamanhos em GB usam 1 GB = 1024³ bytes, como o Explorer do Windows | rule | CAP-settings, CAP-monitor | PROM-012 |
| RULE-13 | Toda ação que remove dados ou muda a proteção de um caminho abre um modal do próprio design com título que nomeia ação e objeto, linha de consequência que diz se é reversível, botão com o verbo e "Cancelar"; o foco fica preso e Esc cancela; nunca `alert`, `confirm` ou `prompt` nativos | rule | feature-wide | regra status-change-confirmation |
| RULE-14 | Raiz extra fica no `C:`, fora de `Windows`, `Program Files`, `%APPDATA%`, `%LOCALAPPDATA%` e dos locais do catálogo, sem sobrepor outra raiz; regras de projeto só casam com pasta cujo pai é raiz de projeto fora de outro `node_modules` ou de pasta de extensão; candidato dentro de candidato não aparece | rule | CAP-scan, CAP-settings | F9, PROM-003 |
| RULE-15 | Com um lote em execução, nova varredura, outro lote e as ações da quarentena ficam desabilitados com o motivo; uma lista nova nunca substitui seleção em andamento nem modal aberto; abrir o app de novo traz a janela existente | rule | CAP-execution, CAP-quarantine, CAP-scan | inferência de concorrência |
| RULE-16 | A data de expiração e o local de cada item da quarentena ficam fixos na confirmação do lote; mudar retenção ou destino vale só para lotes novos, e os itens antigos continuam restauráveis e expiram no local antigo | invariant | CAP-quarantine, CAP-settings | REVIEW-REF2-001, F10 |

## Decision Branches

| Branch | Condition | Expected behavior | AC |
|---|---|---|---|
| BR-01 | O provedor escolhido falha, não está instalado ou não tem login | O app tenta o outro provedor; sem nenhum, a lista segue só com as regras e o aviso "Revisão por IA indisponível" | AC-17 |
| BR-02 | A IA não responde em 120 s | A lista por regras continua utilizável e mostra o aviso de IA indisponível | AC-17 |
| BR-03 | A resposta da IA não passa no schema | O item fica com o texto fixo da regra; nada quebra na lista | AC-15 |
| BR-04 | A IA recomenda apagar um item que a regra marcou como incerto ou protegido | A recomendação é ignorada e a categoria da regra se mantém | AC-18 |
| BR-05 | O espaço oscila perto do aviso ou o app reinicia já abaixo dele | Só conta novo cruzamento depois de voltar acima de aviso + 1 GB (ou ao iniciar o app e salvar limites), e análises automáticas ficam a pelo menos 6 h uma da outra | AC-03 |
| BR-06 | A varredura não encontra candidatos | Estado vazio "Nada a limpar" com o espaço atual | AC-13 |
| BR-07 | Um item mudou entre a varredura e a execução (projeto ficou ativo, pasta recebeu arquivos novos, virou protegido) | O item é pulado com o motivo ("o projeto ficou ativo", "mudou desde a varredura") | AC-26 |
| BR-08 | O `D:` está indisponível ou sem espaço | Itens incertos são pulados e nunca apagados de vez; a quarentena mostra o estado de `D:` indisponível | AC-29, AC-37 |
| BR-09 | Arquivo em uso ou acesso negado | Falha só daquele item, com o motivo; o lote continua | AC-30 |
| BR-10 | O usuário cancela o lote | O app termina o item atual e para; os restantes ficam como não processados | AC-31 |
| BR-11 | O app fecha ou o Windows desliga no meio do lote | Ao reabrir, o app mostra o lote interrompido e retoma ou desfaz o item que estava em andamento | AC-32 |
| BR-12 | O usuário recusa o pedido de elevação UAC na compactação | Mensagem "Permissão de administrador recusada" com "Tentar de novo" e "Pular" | AC-41 |
| BR-13 | O Docker não está instalado ou não está rodando | A tela Docker explica o estado; o prune fica indisponível até o Docker rodar | AC-38 |
| BR-14 | Ao restaurar, arquivos com o mesmo nome já existem no caminho original | Esses arquivos não são sobrescritos e aparecem como conflito; o resto volta; os arquivos em conflito ficam na quarentena com a data de expiração original | AC-35 |
| BR-15 | O usuário digita um limite crítico maior ou igual ao aviso | Erro no campo, "precisa ser menor que o aviso", e salvar fica bloqueado | AC-44 |
| BR-16 | O usuário recusa a elevação UAC num lote com itens de `windows-temp` | Esses itens falham com "permissão recusada" e o lote segue | AC-55 |
| BR-17 | A resposta da IA chega depois que o usuário marcou itens, com o modal aberto ou com o lote em execução | A resposta atualiza só a lista; o modal aberto e o lote confirmado não mudam | AC-53 |
| BR-18 | O contexto atual do Docker não é o engine local do Docker Desktop | A tela mostra o contexto e bloqueia o prune com a explicação | AC-38 |
| BR-19 | O app fecha ou o PC desliga durante a compactação | Ao reabrir, o app confere que o disco foi desanexado e mostra o resultado e o estado do arquivo | AC-41 |
| BR-20 | Uma pasta candidata contém um caminho protegido | A pasta aparece como protegida ("contém …") e não pode ser marcada | AC-10 |
| BR-21 | Os candidatos não cabem no limite de uma chamada de IA | Os grupos que não couberem ficam com o texto da regra e a lista informa quantos não foram revisados | AC-53 |
| BR-22 | O Windows abre o app no login pela entrada do início automático | O app nasce só na bandeja, sem a janela principal; se já houver uma instância, ela não abre a janela | AC-49 |
| BR-23 | "Iniciar com o Windows" ligado, mas a entrada foi desligada fora do app (Gerenciador de Tarefas) ou aponta para outro executável | Ao abrir, o app grava a entrada de novo apontando para o executável que está rodando; o interruptor do app é o único controle | AC-49 |

## Acceptance Criteria

| AC | CAP | Observable behavior | Evidence |
|---|---|---|---|
| AC-01 | CAP-monitor | Com o app aberto, o espaço livre do `C:` é lido a cada 60 s por padrão; o estado é saudável com 15 GB ou mais, aviso abaixo de 15 GB e crítico abaixo de 5 GB, e o ícone da bandeja muda de acordo | teste automatizado (`cargo test`) da classificação por limite + smoke manual no app real |
| AC-02 | CAP-monitor | Ao entrar no crítico, chega uma vez por cruzamento uma notificação nativa do Windows com "Revisar", que abre a Revisão com a lista pronta (ou no estado varrendo, se a análise ainda estiver rodando), e "Depois", que só a fecha; o texto inclui "Nada é apagado sem você." (RULE-08) | smoke manual no app real com limite crítico ajustado acima do espaço atual |
| AC-03 | CAP-monitor, CAP-ai-review | Cruzar o aviso dispara uma varredura e uma revisão por IA em segundo plano; leituras que oscilam abaixo de aviso + 1 GB não disparam outra; iniciar o app ou salvar limites já abaixo do aviso conta como cruzamento; duas análises automáticas ficam a pelo menos 6 h uma da outra, salvo ao entrar no crítico com lista de mais de 1 h (RULE-08) | teste automatizado com sequência simulada de leituras e relógio simulado |
| AC-04 | CAP-monitor | O ícone da bandeja fica legível e distinguível nos três estados na barra de tarefas clara e escura, sem depender só da cor; o clique abre o resumo com espaço livre, estado, "Analisar agora" e "Abrir" | smoke manual nos temas claro e escuro do Windows |
| AC-05 | CAP-monitor | Com a janela fechada por 10 min, o processo ocioso na bandeja usa em média menos de 1% de CPU, e a memória não cresce mais de 10% em uma hora ociosa | medição manual do QA com `Get-Process` no início e no fim da hora |
| AC-06 | CAP-dashboard | O Painel abre com a Régua do C: (espaço livre, marcas de aviso e crítico) e os widgets Lista pronta, Docker, Maiores fontes no C:, Quarentena e Última limpeza, todos com dados reais; antes da primeira análise, os widgets que dependem dela mostram o estado vazio com "Analisar agora"; depois de um lote, os números mudam | smoke manual no app real |
| AC-07 | CAP-dashboard | Cada widget leva à tela correspondente; clicar numa fonte em "Maiores fontes no C:" abre a Revisão filtrada por aquela fonte | smoke manual no app real |
| AC-08 | CAP-scan | "Analisar agora" mostra o estado de carregamento (varrendo, com progresso) e termina com a lista; cada candidato tem caminho, tamanho, idade, regra, categoria, projeto e sinal de ativo; a varredura cobre `C:\dev\**`, os locais do catálogo e as raízes extras | teste automatizado com árvore de fixture + smoke manual |
| AC-09 | CAP-scan | Cada regra do catálogo do MVP encontra o seu padrão e ignora casos parecidos (ex.: `target` sem `CACHEDIR.TAG` não é candidato; `node_modules` sem `package.json` no pai, dentro de outro `node_modules` ou de pasta de extensão não é candidato) (RULE-14) | teste automatizado por regra, com fixture positiva e negativa |
| AC-10 | CAP-scan, CAP-review | Caminhos protegidos e pastas candidatas que contêm um caminho protegido aparecem só no filtro "Protegido", com o motivo ("contém …"), e não podem ser marcados; a execução repete a checagem (RULE-04) | teste automatizado com fixtures `dist\.git`, `target` com subpasta protegida pelo usuário e `.claude\projects\x\memory` + smoke manual |
| AC-11 | CAP-scan, CAP-review | Itens de projeto com commit ou arquivo modificado nos últimos 14 dias aparecem como ativos e nunca vêm marcados; o usuário pode marcá-los à mão, e o item executa se o projeto já estava ativo na varredura (RULE-03, RULE-05) | teste automatizado com repositório git de fixture |
| AC-12 | CAP-scan, CAP-execution | A medição não entra em links simbólicos nem junções, e a exclusão de uma pasta que contém uma junção remove o link e deixa o alvo intacto (RULE-11) | teste automatizado com junção de fixture |
| AC-13 | CAP-scan | Sem candidatos, a Revisão mostra "Nada a limpar" com o espaço atual; um local sem permissão de leitura aparece como não lido e não interrompe a varredura | teste automatizado + smoke manual |
| AC-14 | CAP-ai-review | A chamada à IA leva só metadados (caminho, tamanho, idade, regra, data do último commit) agrupados numa chamada por análise; nenhum conteúdo de arquivo sai (RULE-07) | teste automatizado do payload montado |
| AC-15 | CAP-ai-review | A resposta é validada por schema com risco, explicação em pt-BR, regenerável, custo de regenerar e recomendação; resposta inválida deixa o item com o texto fixo da regra | teste automatizado com respostas de fixture válidas e inválidas |
| AC-16 | CAP-ai-review | O Claude Code é chamado com `-p --no-session-persistence --output-format json --json-schema` e o Codex com `exec --ephemeral --sandbox read-only --output-schema`, ambos em pasta de trabalho vazia, sem ferramentas, hooks nem MCP; resposta com chamada de ferramenta é descartada; depois de uma análise real, nenhuma sessão nova aparece em `%USERPROFILE%\.claude\projects` nem em `%USERPROFILE%\.codex\sessions` (RULE-07) | teste automatizado da linha de comando + smoke manual com o log JSON da CLI (0 chamadas de ferramenta) e as pastas comparadas antes e depois |
| AC-17 | CAP-ai-review | A lista por regras aparece assim que a varredura termina, com "IA analisando os metadados…", e as explicações chegam depois; se o provedor escolhido falhar e "Se o provedor falhar, tentar o outro" estiver ligado, o app tenta o outro; sem resposta dentro de "Desistir da IA após" (120 s por padrão, para a análise inteira) ou sem provedor, a lista segue com o aviso "Revisão por IA indisponível" e "Tentar de novo" | teste automatizado com provedor simulado (falha, lentidão) + smoke manual |
| AC-18 | CAP-ai-review | Uma recomendação da IA que promove um item incerto ou protegido para exclusão é ignorada; rebaixar de apagar para quarentena ou manter é aceito (RULE-02) | teste automatizado com resposta de fixture |
| AC-19 | CAP-ai-review, CAP-review | O detalhe do item mostra a explicação, o custo de regenerar, o destino (apagar de vez ou quarentena) e o projeto; sem IA, mostra o texto fixo da regra | smoke manual no app real |
| AC-20 | CAP-review | A Revisão agrupa por categoria, filtra por Tudo, Regenerável, Incerto e Protegido, busca por caminho ou regra, mostra o total recuperável e, sem resultado, "Nenhum item com esse filtro." | smoke manual no app real |
| AC-21 | CAP-review | Só itens regeneráveis de projetos inativos vêm marcados; "Selecionar recomendados" volta a esse conjunto e "Desmarcar tudo" limpa a seleção; marcar ou desmarcar atualiza "N itens · X GB", a contagem de quarentena e a projeção na Régua do C: | teste automatizado da pré-seleção + smoke manual |
| AC-22 | CAP-review | "Ignorar" tira o item desta análise e "Ignorar sempre" o transforma em caminho protegido; os dois oferecem "Desfazer" | smoke manual no app real |
| AC-23 | CAP-review | "Revisar e confirmar" abre um modal do próprio design com título "Limpar N itens (X GB) do C:?", a lista do que será apagado de vez ("Não dá para desfazer."), a do que vai para a quarentena ("Restaurável por 7 dias", com a data de saída do `D:`), a linha de comando de cada item por comando e, com o `D:` indisponível, o aviso de que os incertos serão pulados; o botão é "Limpar X GB"; "Cancelar" e Esc fecham sem agir (RULE-01, RULE-13) | smoke manual no app real |
| AC-24 | CAP-review, CAP-execution | O executor só aceita um lote vindo da confirmação do modal; o monitor, a IA e os temporizadores não iniciam exclusão de candidatos; a única remoção sem novo clique é a expiração declarada no lote (RULE-01) | teste automatizado do executor + revisão de código |
| AC-25 | CAP-execution | A tela de execução mostra o progresso por item e termina com o espaço liberado de fato no `C:` (medido antes e depois) e o total enviado à quarentena | smoke manual no app real |
| AC-26 | CAP-execution | Antes de cada item, o app aplica a RULE-05; o item que falhar aparece como pulado com o motivo ("pulado: o projeto ficou ativo", "pulado: mudou desde a varredura"); entradas que surgiram ou passaram da idade depois da varredura nunca entram no lote (RULE-05) | teste automatizado com estado alterado entre varredura e execução |
| AC-27 | CAP-execution | Itens regeneráveis são apagados de vez; regras com comando oficial usam o comando: o item mostra "até X GB (estimativa)" e o resultado mostra o medido; arquivos com mais de um hard link não contam no tamanho de `node_modules`, e `pnpm store prune` roda depois dos `node_modules` do mesmo lote (RULE-10) | teste automatizado da ação e da ordem por regra + smoke manual |
| AC-28 | CAP-execution, CAP-quarantine | Na quarentena, cada item é copiado para o destino, conferido e só então apagado da origem; se a conferência falhar, a origem fica intacta e o item aparece como falho; se apagar a origem falhar no meio, o app devolve à origem o que já apagou a partir da cópia conferida, e item falho nunca expira (RULE-06) | teste automatizado com cópia corrompida e arquivo bloqueado simulados |
| AC-29 | CAP-execution | Com o `D:` indisponível ou sem espaço, os itens incertos do lote são pulados com o motivo e nenhum é apagado de vez (RULE-06) | teste automatizado com destino indisponível |
| AC-30 | CAP-execution | Arquivo em uso ou acesso negado faz falhar só aquele item, com o motivo; o lote segue e o resultado aparece como parcial | teste automatizado com arquivo bloqueado + smoke manual |
| AC-31 | CAP-execution | "Cancelar" termina o item atual e para; os itens restantes aparecem como não processados e nada além do já feito muda | teste automatizado + smoke manual |
| AC-32 | CAP-execution | Se o app fechar no meio de um lote, ao reabrir ele mostra o lote interrompido com o estado de cada item e retoma ou desfaz o item em andamento, sem deixar cópia parcial na quarentena nem origem apagada sem cópia; os itens que não tinham começado ficam como "não processado" e só rodam num novo lote confirmado | teste automatizado com interrupção simulada no meio da cópia |
| AC-33 | CAP-execution | Cada lote entra no Histórico com data, gatilho ("Analisar agora", aviso ou crítico, sempre "confirmada por você"), itens, GB e o detalhe por item com regra e resultado; sem lotes, o Histórico mostra "Nenhuma limpeza ainda."; o log local em `%APPDATA%` guarda a auditoria, as leituras de espaço e os tokens de cada análise | teste automatizado do registro + smoke manual do Histórico |
| AC-34 | CAP-quarantine | A Quarentena lista caminho original, tamanho, data de entrada e data de expiração, e informa que a saída do `D:` na expiração foi autorizada na confirmação do lote | smoke manual no app real |
| AC-35 | CAP-quarantine | "Restaurar" abre um modal e, confirmado, devolve o item arquivo a arquivo (copia, confere, apaga da quarentena); arquivos que já existem no caminho original não são sobrescritos e aparecem como conflito, e o resto volta | teste automatizado com conflito parcial + smoke manual |
| AC-36 | CAP-quarantine | "Apagar agora" abre um modal destrutivo e, confirmado, remove o item do `D:`; a expiração remove do `D:` os itens que passaram da data fixada na confirmação (7 dias por padrão), inclusive os vencidos com o app fechado, na próxima abertura, e registra no Histórico; mudar a retenção não altera itens antigos (RULE-01, RULE-16) | teste automatizado com relógio simulado + smoke manual |
| AC-37 | CAP-quarantine | A Quarentena mostra o estado vazio e, com o `D:` indisponível, o aviso de que restaurar e expirar ficam pausados até o `D:` voltar | smoke manual no app real |
| AC-38 | CAP-docker | A tela Docker acha o `docker_data.vhdx` pelo local configurado no Docker Desktop (não pelo caminho padrão) e mostra o tamanho físico, o uso real (imagens, build cache, containers, volumes e quanto é recuperável), o contexto do Docker e as distros WSL com o local de cada disco, com aviso e guia para a que estiver no `C:`; contexto que não é o engine local bloqueia o prune com a explicação; sem Docker instalado ou rodando, explica o estado | teste automatizado da descoberta do caminho e do contexto com config de fixture + smoke manual com Docker rodando e parado |
| AC-39 | CAP-docker | Etapa 1: o modal do prune vem com cache de build sem uso e imagens órfãs marcados, e com todas as imagens sem uso, containers parados e volumes anônimos desmarcados e com aviso; marcar containers e volumes juntos avisa que dados de bancos sem volume nomeado se perdem, e os volumes são podados antes dos containers; volumes nomeados não aparecem; o resultado mostra o espaço liberado dentro do disco virtual e "O C: ainda não mudou" | teste automatizado dos comandos e da ordem por opção + smoke manual |
| AC-40 | CAP-docker | Etapa 2: "Parar o Docker…" abre o modal "Parar o Docker e o WSL agora?" listando os containers em execução e avisando que todas as distros WSL param; cancelar mantém tudo rodando | smoke manual no app real |
| AC-41 | CAP-docker | Etapa 3: só com nenhuma distro rodando, o arquivo livre e o usuário confirmando que o PC está na tomada (o modal recomenda backup dos volumes nomeados e não abrir Docker ou WSL durante), a compactação pede UAC, usa `Optimize-VHD -Mode Full` em montagem só leitura (ou `diskpart compact vdisk` sem Hyper-V), desanexa o disco mesmo com erro e mostra o tamanho antes e depois; recusar a elevação mostra "Permissão de administrador recusada" com "Tentar de novo" e "Pular"; se o app fechar no meio, ao reabrir confere que o disco foi desanexado e mostra o resultado (RULE-09) | teste automatizado das pré-condições e da sequência montada + smoke manual com medição do arquivo |
| AC-42 | CAP-docker | Etapa 4: o app oferece reiniciar o Docker ou deixá-lo parado | smoke manual no app real |
| AC-43 | CAP-docker | O guia "Mover o disco do Docker para o D:" mostra os passos e o ganho estimado e, com o Docker Desktop abaixo da 4.98.0, avisa para atualizar antes de mover; depois da mudança, a tela mostra que o disco não está mais no `C:` | smoke manual no app real |
| AC-44 | CAP-settings | Configurações tem: aviso de 1 a 200 GB (padrão 15) e crítico abaixo do aviso (padrão 5); leitura de 10 a 3600 s (60); "Desistir da IA após" de 30 a 600 s (120); retenção da quarentena de 1 a 90 dias (7); projeto ativo de 1 a 90 dias (14); destino da quarentena fora do `C:` e das raízes, criado se não existir; provedor (Claude Code, Codex ou sem IA, com a chamada exibida) e "Se o provedor falhar, tentar o outro"; início com o Windows (ligado) e tema; números com máscara e vírgula decimal, validação ao sair do campo e ao salvar, erro no campo com a faixa esperada e `aria-invalid` (RULE-12) | teste automatizado que preenche o formulário com valores válidos e inválidos + smoke manual |
| AC-45 | CAP-settings | Salvar mostra "Configurações salvas.", grava em `%APPDATA%` e aplica os novos valores sem reiniciar o app; "Voltar aos padrões" devolve os valores padrão ao formulário antes de salvar | smoke manual no app real |
| AC-46 | CAP-settings | Caminho protegido aceita pasta ou padrão com curinga (ex.: `**\.git`); raiz extra precisa ser pasta existente dentro da RULE-14; caminhos e raízes só se adicionam ou removem, porque o caminho é a própria identidade; remover pede confirmação num modal; proteções embutidas têm o rótulo "embutido" e não podem ser removidas (RULE-04, RULE-14) | teste automatizado que adiciona e remove pelo formulário + smoke manual |
| AC-47 | CAP-dashboard, CAP-review | Na primeira abertura, um tour de 5 passos apresenta régua, fontes, IA, confirmação e Docker; o botão de ajuda reabre o tour | smoke manual no app real |
| AC-48 | CAP-install | O instalador gerado pelo bundler do Tauri instala o app no Windows 11; o app abre na bandeja e a desinstalação não apaga a quarentena no `D:` nem os dados em `%APPDATA%`; reinstalar retoma a quarentena e o histórico | smoke manual de instalação e desinstalação |
| AC-49 | CAP-install | Com "Iniciar com o Windows" ligado, o app abre minimizado na bandeja após o login; só uma instância roda por vez. Desligar e salvar remove a entrada; ligar e salvar grava de novo | e2e do binário de release aberto com `--minimized` (só a bandeja, janela principal escondida até "Abrir") + smoke manual após reinício do Windows e conferência da entrada em `HKCU\...\CurrentVersion\Run` |
| AC-50 | CAP-install | O processo do app roda sem elevação; a elevação aparece só nas operações da RULE-09 (RULE-09) | inspeção manual do processo no Gerenciador de Tarefas + smoke manual |
| AC-51 | CAP-dashboard, CAP-review | Toda ação funciona pelo teclado com foco visível; modais prendem o foco e fecham com Esc; o contraste é de pelo menos 4,5:1 nos temas tinta e porcelana; estados nunca dependem só da cor | verificação manual com teclado + medição de contraste |
| AC-52 | CAP-dashboard, CAP-review | Com `prefers-reduced-motion` ativo, as transições vão a 0 ms e o progresso da varredura fica estático | smoke manual com a opção de animação do Windows desligada |
| AC-53 | CAP-ai-review, CAP-review | Quando a IA rebaixa um item para quarentena, o detalhe e o modal mostram o novo destino; "manter" desmarca o item, que continua marcável com o aviso da IA; resposta que chega depois de o usuário marcar itens atualiza só a lista, nunca um modal aberto nem um lote confirmado; candidatos vão agrupados por regra e projeto e, se não couberem no limite por chamada, os grupos restantes ficam com o texto da regra e a lista diz quantos não foram revisados (RULE-02) | teste automatizado com respostas de fixture + smoke manual |
| AC-54 | CAP-execution, CAP-quarantine, CAP-scan | Com um lote em execução, "Analisar agora", outro lote e as ações da quarentena ficam desabilitados com o motivo; uma lista nova não substitui seleção nem modal aberto e aparece como "Nova lista pronta"; abrir o app de novo traz a janela existente (RULE-15) | teste automatizado + smoke manual |
| AC-55 | CAP-execution | Num lote com itens de `windows-temp`, a elevação é pedida uma vez; recusada, esses itens falham com "permissão recusada" e o lote segue (RULE-09) | smoke manual recusando o UAC |
| AC-56 | CAP-review, CAP-quarantine, CAP-docker, CAP-settings | Todo modal de remoção ou de mudança de proteção (lote, restaurar, apagar agora, remover protegido, prune, parar o Docker, compactar) tem título com ação e objeto, linha de consequência que diz se é reversível, botão com o verbo e "Cancelar"; "Cancelar" e Esc não executam nada (RULE-13) | teste automatizado de UI percorrendo confirmar e cancelar em cada modal + smoke manual |

## Open questions

Nenhuma pergunta bloqueia o PRD.

- **Pergunta 7 (Docker):** respondida pela pesquisa em `researchs/docker-desktop-vhdx-reclaim-2026/summary.md`. O método de compactação e o comportamento da mudança de local estão na seção "Docker: procedimento pesquisado".
- **Pergunta 8 (limpezas oficiais do Windows):** respondida pela pesquisa em `researchs/windows-dev-junk-catalog-2026/summary.md`. DISM, cleanmgr e o cache do Delivery Optimization ficam para a V1 (ver o fim do catálogo).
- **Pergunta 10 (desempenho e custo):** testável, sem bloqueio. As metas de varredura e a linha de base de tokens estão em "Success metrics" e são medidas no QA.
- **Pergunta 14 e 15:** fora do escopo (ver "Out of scope").
- **Pergunta 16 (catálogo ampliado):** respondida pela pesquisa em `researchs/windows-dev-junk-catalog-2026/summary.md`; regras incorporadas ao catálogo do MVP.
- **Formato do instalador (MSI ou NSIS):** decisão técnica do `@planner`; não muda o comportamento do produto.
