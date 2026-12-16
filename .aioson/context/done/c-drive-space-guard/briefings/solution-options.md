---
slug: c-drive-space-guard
created_at: 2026-12-03
recommended: option-a
---

# Solution options — Guardião de espaço do C:

> Exploratório. Nenhuma opção está aprovada aqui; o @product escolhe. O dono já indicou preferência pela Opção A (ver `briefings.md` → Decisões do dono nesta sessão).

Restrições fixas do dono que valem para todas as opções:
- nunca apagar nada sem confirmação explícita do usuário;
- monitorar o `C:` continuamente e agir quando o espaço livre cair;
- usar Claude Code ou Codex "por baixo" para dar inteligência à análise;
- app instalável no Windows (Tauri 2 + Svelte/TS, conforme `project.context.md`).

## Option A — Scanner por regras + IA revisora + fila de confirmação

- Shape: um scanner Rust percorre locais conhecidos (`C:\dev\**`, caches de ferramentas, temp do Windows, dados do Docker/WSL) e aplica um catálogo de regras (ex.: pasta `target` com `CACHEDIR.TAG` ao lado de `Cargo.toml`, `node_modules` com `package.json`, `%LOCALAPPDATA%\Temp`, build cache do Docker). Cada achado vira um **candidato** com caminho, tamanho, idade, regra de origem e categoria. A IA (`claude -p` ou `codex exec` em modo somente-leitura, com saída validada por JSON Schema) recebe **só metadados** dos candidatos e devolve: risco, explicação em pt-BR, se é regenerável, custo de regenerar e recomendação. O usuário revisa e confirma. Quem executa a remoção é o app, nunca a IA.
- Operational surface: ícone na bandeja (estado do `C:`), notificação, janela com painel do disco, fila de revisão de candidatos, histórico de limpezas, quarentena no `D:`, configurações (limites, escopo, provedor de IA, retenção).
- Capability candidates and conditional lenses: monitor de espaço livre com dois limites; catálogo de regras; varredura incremental; chamada de IA com fallback sem IA; fila de revisão com seleção individual e em lote; exclusão por categoria (definitiva para regenerável, quarentena no `D:` para incerto); ações especiais para Docker (prune + compactar `.vhdx`, mover imagem de disco para o `D:`); log de auditoria.

| Object | Parent / owner | Required actions | Management surface | Empty / error states |
|---|---|---|---|---|
| Leitura de disco (snapshot) | Monitor | gerada; listar histórico | painel do disco + ícone da bandeja | sem leitura ainda; drive inacessível |
| Varredura (scan run) | Monitor/usuário | iniciar manual, cancelar, ver resultado | painel → "Analisar agora" | varredura em andamento; falhou; nada encontrado |
| Candidato | Varredura | listar, filtrar, ver detalhe, selecionar, ignorar, ignorar sempre | fila de revisão | nenhum candidato; IA indisponível (só regras) |
| Regra de limpeza | Catálogo (embutido + do usuário) | listar, ativar/desativar, criar/editar/excluir regra do usuário | configurações → regras | regra inválida; caminho inexistente |
| Caminho protegido | Configurações | adicionar, remover, listar | configurações → proteção | — |
| Lote de limpeza | Usuário (confirmação) | confirmar, acompanhar progresso, ver resultado | modal de confirmação + histórico | falha parcial (arquivo em uso, sem permissão) |
| Item em quarentena | Lote de limpeza | listar, restaurar, apagar agora, expirar após N dias | tela de quarentena | quarentena vazia; `D:` sem espaço; destino original ocupado |
| Configuração | App | editar limites, escopo, provedor de IA, retenção, autostart | configurações | valor inválido |

- Value / Risk / Effort / Completeness: valor alto (cobre ~60 GB+ identificáveis hoje com regras conhecidas); risco baixo-médio (a IA não descobre caminhos, só classifica; o conjunto apagável é delimitado pelas regras); esforço médio; completude alta para o problema descrito.

## Option B — IA investigadora livre

- Shape: ao atingir o limite, o app lança Claude Code/Codex em sandbox somente-leitura com uma missão ("encontre o que pode ser removido no C:") e recebe um plano em JSON. O app mostra o plano e executa o que for confirmado.
- Operational surface: igual à A, mas a fila de revisão nasce do plano da IA, não das regras.
- Capability candidates: prompt de missão, limites de tempo/tokens, validação do plano contra caminhos protegidos, deduplicação de achados.
- Value / Risk / Effort / Completeness: valor potencialmente maior para lixo desconhecido; risco médio-alto (resultados variam a cada execução, mais caminhos expostos ao provedor, consumo de cota imprevisível, execução lenta numa hora crítica de pouco espaço); esforço médio; completude depende da qualidade do modelo.

## Option C — Só regras determinísticas (IA na V2)

- Shape: a Opção A sem a etapa de IA. Explicações vêm de textos fixos por regra.
- Value / Risk / Effort / Completeness: valor médio-alto; risco baixo; esforço baixo; não atende ao desejo explícito de "ficar inteligente" no MVP.

## Option D — Prevenção estrutural (complemento, não substituto)

- Shape: além de limpar, o app detecta **geradores de lixo mal posicionados** e sugere correções permanentes: imagem de disco do Docker no `C:` → mover para o `D:`; `target` do Cargo por projeto → `CARGO_TARGET_DIR` compartilhado no `D:`; cache npm/pnpm no `C:` → mover para o `D:`; diretórios espúrios criados por bug de conversão de caminho (ex.: `aioson-play-online\C:\Program Files\Git\home\jaime`).
- Value / Risk / Effort / Completeness: valor alto e duradouro (ataca a causa); risco médio (mudanças de configuração afetam fluxo de build); esforço baixo-médio se for só "recomendação guiada" e não automação.

## Comparison

| Option | Value | Risk | Effort | Completeness | Recommended |
|---|---|---|---|---|---|
| A — Regras + IA revisora | Alto | Baixo-médio | Médio | Alta | Sim |
| B — IA investigadora livre | Alto (incerto) | Médio-alto | Médio | Variável | Não no MVP |
| C — Só regras | Médio-alto | Baixo | Baixo | Média (sem IA) | Fallback |
| D — Prevenção estrutural | Alto (duradouro) | Médio | Baixo-médio | Complementar | Sim, como complemento à A (ao menos para o Docker) |

## Recommendation

Opção A como base, com a Opção C embutida como fallback (o app funciona mesmo sem IA disponível ou logada) e a Opção D aplicada ao menos ao caso do Docker, que o dono já aprovou ("mover para o D: + limpar"). A Opção B fica como candidata a V2 ("investigação profunda sob demanda").
