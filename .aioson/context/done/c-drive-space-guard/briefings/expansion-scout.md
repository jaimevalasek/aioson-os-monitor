# Expansion Scout - Guardião de espaço do C:

## Why Scout
- Trigger: superfície operacional rica: monitor contínuo, painel, automação por limite, fila de revisão/confirmação, histórico, quarentena e integração com IA.
- Prior expansion artifacts found: nenhum (projeto novo; sem `plans/`, sem `features/`).

## Possibility Map

| Candidate | User moment and mechanism | Before → after value | Evidence or hypothesis | Cost / downside | Bucket / disposition | Observable check |
|---|---|---|---|---|---|---|
| Estimativa de "custo de regenerar" por candidato | Na revisão, cada item mostra o que acontece se apagar (ex.: "próximo `cargo build` do aioson-play recompila do zero, alguns minutos") | Antes: medo de apagar `target` e perder tempo. Depois: decisão informada | Hipótese; a IA já recebe o tipo do candidato e pode estimar | Estimativa imprecisa | Recommended MVP (campo da resposta da IA) | Cada candidato de regra `cargo-target`/`node_modules` exibe custo de regenerar |
| Sinal de "projeto ativo" | Rebaixar candidatos de projetos mexidos recentemente (mtime/último commit) e priorizar projetos parados | Evita apagar `target` de projeto em uso hoje | Evidência: `aioson-play` tem `target` de 19,6 GB e está em desenvolvimento ativo | Precisa ler o git log/mtime | Recommended MVP | Projeto com commit < N dias aparece como "ativo" e não vem pré-selecionado |
| Proteção de artefatos únicos | `release-artifacts`, bancos `aios.sqlite`, `chat-sessions` nunca entram pré-selecionados | Evita perda irreversível | Evidência: `aioson-play/release-artifacts` tem 3,5 GB; `.aioson/runtime/aios.sqlite` existe | Falsos negativos (deixa espaço na mesa) | Core | Esses caminhos aparecem como "protegido" ou "quarentena", nunca como "apagar de vez" |
| Diagnóstico de "quem encheu o C:" | O painel mostra o crescimento por fonte entre leituras (ex.: "Docker +6 GB nesta semana") | Antes: só sabe que encheu. Depois: sabe a causa | Hipótese; requer histórico de leituras por fonte | Armazenamento local de séries | Optional V1 | Painel lista as 3 fontes que mais cresceram desde a última leitura |
| Guia de mudança do Docker para o D: | Detecta a imagem de disco do Docker no `C:` e oferece um passo a passo guiado | Resolve a causa nº 1 (118 GB) de uma vez | Evidência: `C:\WSL\DockerDesktopData\disk\docker_data.vhdx` = 118,33 GB | Mexe na configuração do Docker Desktop; precisa de parada | Recommended MVP (aprovado pelo dono como direção) | Com o Docker no `C:`, o painel exibe um card "Mover para o D:" com estimativa de ganho |
| Compactação de `.vhdx` | Depois do prune, compactar o disco virtual para devolver o espaço ao `C:` | Sem compactar, o prune libera espaço **dentro** do `.vhdx` mas não no `C:` | Fato técnico do formato VHDX dinâmico (precisa de confirmação no procedimento: ver pergunta 7 do briefing) | Precisa de `wsl --shutdown`/parar o Docker e de elevação | Recommended MVP | Após compactar, o tamanho do `.vhdx` no disco cai e o espaço livre do `C:` sobe |
| Detecção de diretórios espúrios | Encontrar pastas criadas por bug de conversão de caminho (ex.: `aioson-play-online\C:\Program Files\Git\home\jaime`) | Limpa lixo invisível e aponta o bug na ferramenta de origem | Evidência: pasta observada em 2026-12-03 | Pequeno ganho de espaço | Optional V1 | Varredura lista pastas com nome `C:` ou `Program Files` aninhadas dentro de projetos |
| Recomendações de prevenção (`CARGO_TARGET_DIR`, cache npm no D:) | Card de "economia permanente" | Evita reacumular lixo | Hipótese; muda o fluxo de build | Pode quebrar scripts que assumem `./target` | V2 / Later | — |
| Investigação profunda com IA livre | Botão sob demanda que deixa a IA explorar o disco | Acha lixo fora do catálogo | Opção B das soluções | Custo, imprevisibilidade, exposição de caminhos | V2 / Later | — |
| Limpeza automática agendada sem confirmação | — | — | Contradiz a regra do dono "nunca apagar sozinho" | — | Cut List | — |

## Operational Surface Map

| Object | Parent / owner | Lifecycle states | Required actions | Management surface | Empty / error states | Bucket |
|---|---|---|---|---|---|---|
| Leitura de disco | Monitor | gerada | ver atual; histórico curto | ícone da bandeja + painel | primeira execução sem dados | Core |
| Varredura | Monitor / usuário | pendente, rodando, concluída, falhou, cancelada | iniciar manual, cancelar, ver resultado | painel → "Analisar agora" | nada encontrado; falha de permissão; IA indisponível (degrada para só regras) | Core |
| Candidato | Varredura | novo, selecionado, ignorado, ignorado sempre, executado, falhou | listar, filtrar por categoria/risco, ver detalhe, (des)selecionar, ignorar | fila de revisão | fila vazia ("nada a limpar") | Core |
| Lote de limpeza | Usuário | confirmado, executando, concluído, parcial, falhou | confirmar, ver progresso, ver resultado | modal de confirmação + histórico | arquivo em uso; acesso negado; elevação recusada | Core |
| Item em quarentena | Lote | em quarentena, restaurado, expirado, apagado | listar, restaurar, apagar agora | tela de quarentena | vazia; `D:` cheio; destino original já existe | Core (dono aprovou exclusão por categoria) |
| Regra de limpeza | Catálogo embutido / usuário | ativa, inativa | listar, ativar/desativar; criar/editar/excluir regra do usuário | configurações → regras | padrão inválido | Embutidas: Core; regras do usuário: decisão em aberto (pergunta 9) |
| Caminho protegido | Configurações | ativo | adicionar, remover, listar | configurações → proteção | — | Core |
| Configuração | App | — | editar limites (aviso/crítico), escopo, provedor de IA, retenção da quarentena, autostart | configurações | valor inválido | Core |

## Missing Management Surfaces
- Regras do usuário: o dono disse que "vai definir" limpezas. Se isso significa criar regras próprias, o CRUD de regras do usuário vira Core. Hoje está em aberto (pergunta 9 do briefing).
- Histórico/auditoria: só leitura (gerado), sem CRUD. Excluir o histórico não se aplica no MVP.

## Likely MVP Shape
- Core: monitor com dois limites, varredura por regras embutidas, IA revisora com fallback sem IA, fila de revisão, confirmação, exclusão por categoria com quarentena no `D:`, caminhos protegidos, histórico, bandeja + notificação, instalador.
- Recommended MVP: custo de regenerar; sinal de projeto ativo; guia de mudança do Docker para o `D:` + prune + compactação do `.vhdx`.
- Not enough evidence yet: procedimento exato de compactação (Optimize-VHD vs diskpart vs disco esparso); limpezas oficiais do Windows (DISM/Storage Sense) vs exclusão direta.

## Discussion Questions
- [decision-required] Regras próprias do usuário entram no MVP ou só o catálogo embutido?
- [decision-required] Provedor de IA padrão: Claude Code, Codex, ou seletor com fallback?
- [research-able] Procedimento seguro de compactação do `docker_data.vhdx` no Windows 11 Pro.
- [testable] Tempo de varredura do `C:\dev` em Rust e custo de tokens por análise só com metadados.

## Do Not Pull Into MVP Yet
- Investigação livre com IA (Opção B).
- Aplicar automaticamente mudanças de configuração preventivas (`CARGO_TARGET_DIR`, cache npm).
- Distribuição para outras pessoas / multiusuário.
- Qualquer limpeza sem confirmação.

## Recommendation
Proceed to product definition? **only after questions**: as perguntas 9 (regras do usuário) e 2 (provedor de IA) mudam o escopo do Core; as demais podem seguir como pesquisa/teste no @product/@planner.

## Required Trace
- Prior expansion artifacts: nenhum.
- Buckets: atribuídos na tabela acima.
- Objetos mapeados: leitura, varredura, candidato, lote, quarentena, regra, caminho protegido, configuração.
- Precisa de aprovação explícita: regras do usuário, provedor de IA, guia do Docker (direção aprovada; procedimento a pesquisar).
- Adiado: IA livre, prevenção automática, multiusuário.
- Efeito na classificação: confirma **SMALL** (integrações: Docker/WSL + CLI de IA; regras condicionais). Se regras do usuário + IA livre entrarem, pode subir para MEDIUM.
