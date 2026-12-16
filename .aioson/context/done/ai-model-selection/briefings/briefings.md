---
slug: ai-model-selection
created_at: 2026-12-12
updated_at: 2026-12-12
source_plans: ["conversational"]
---

# Escolha de modelo e esforço no Aioson OS Monitor

## Context

O dono usa o Monitor no Windows para revisar candidatos à limpeza e receber orientação quando há pressão de recursos. Quer escolher o modelo e o esforço de raciocínio (effort) ao selecionar Claude Code ou Codex. Já havia pedido controle do consumo de tokens e atualização da lista de modelos. A prioridade é conseguir decidir quanto raciocínio pedir em cada provedor e reconhecer o que o Monitor vai usar.

## Problem

Em Configurações → Revisão por IA, escolher o provedor só altera qual CLI será chamada primeiro. O Claude Code recebe esforço baixo fixo. O Codex recebe a opção de ignorar a configuração do usuário e nenhuma escolha explícita de modelo ou esforço. Os dois usos compartilham a preferência. Hoje é impossível confirmar uma combinação específica no Monitor ou reservar outra mais econômica se a primeira falhar. Aumentar o esforço pode consumir mais tempo e tokens. A qualidade da resposta precisa ser avaliada em uso.

## Proposed solution

Manter a escolha entre Claude Code, Codex e Sem IA. Na mesma seção, permitir escolher **Modelo** e **Esforço de raciocínio** para o principal e, com a reserva ligada, para o outro provedor. Mostrar os nomes, a ordem e o efeito das escolhas antes de salvar. Trocar o principal preserva os valores de cada provedor. A mesma escolha vale para a próxima revisão de disco e para a próxima consulta da IA conselheira, quando ligada.

O conjunto original continua disponível como **Padrão do monitor**. No Claude Code isso mantém o modelo da CLI e esforço baixo. No Codex mantém o modelo e o esforço da CLI. Ao escolher um modelo específico, o esforço pode seguir o padrão desse modelo ou um dos níveis compatíveis. Se o modelo mudar e o nível anterior não servir, indicar a mudança para o padrão antes de salvar. Nunca aumentar o esforço por conta própria durante uma tentativa.

Consultar os modelos ao abrir a seção com IA ativa e ao pedir **Atualizar modelos**, sem enviar um prompt de análise. Preservar a escolha se a lista mudar. Mostrar uma falha no provedor afetado com caminho para repetir a consulta ou voltar ao padrão. Se o modelo principal escolhido falhar ou ficar indisponível, só tentar o outro provedor se a reserva estiver ligada, tiver um modelo escolhido e ainda houver tempo. Com a reserva no padrão, desligada ou indisponível, seguir só com as regras locais. Mostrar essa condição junto à reserva e na ordem das tentativas. Com o principal no Padrão do monitor, manter o comportamento anterior.

### Alternatives considered

Uma lista fixa exigiria atualizar o Monitor a cada mudança nas CLIs. Digitação livre aceitaria nomes incompatíveis com a conta. A lista consultada nas instalações do usuário reduz esses dois problemas e exige tratamento da indisponibilidade. Manter apenas as opções atuais impede a escolha pedida.

## Themes

- **Compatibilidade.** Exibir modelos disponíveis para texto e níveis de raciocínio anunciados por modelo e aceitos pelo Monitor. Evitar duplicar apelidos do mesmo modelo. Distinguir a versão escolhida do padrão móvel da CLI. Sem níveis confirmados, explicar por que o ajuste manual fica indisponível. Não oferecer modos que mudem permissões ou duração da tarefa.
- **Preferências.** Usar o fluxo atual de salvar e voltar aos padrões. Manter rascunhos ao alternar provedores e idioma. Reabrir após salvar restaura os valores. Falha de gravação conserva o valor anterior em uso e o rascunho para corrigir. Arquivos antigos mantêm o comportamento atual, inclusive reserva e prazo. Desligar a reserva ou escolher Sem IA conserva preferências inativas. Sem IA impede consultas e análises novas.
- **Execução.** A prévia da chamada acompanha o rascunho e mostra como cada provedor será solicitado. Uma análise iniciada mantém a seleção e o prazo total que recebeu. O Monitor não troca silenciosamente uma escolha explícita por outro modelo do mesmo provedor. O resultado identifica quem respondeu ou por que só as regras foram usadas. A IA conselheira desligada continua desligada. Mantêm-se os limites por episódio, a proteção dos projetos e as restrições de ferramentas e dados.
- **Recuperação.** Distinguir lista em carregamento, vazia, indisponível e escolha ausente de uma lista válida. Uma resposta atrasada não sobrescreve uma escolha mais recente. Não apagar valor salvo ao perder acesso. Permitir editar configurações alheias. Impedir salvar uma nova combinação inválida. A indisponibilidade de uma CLI não bloqueia a outra nem a leitura de pressão.
- **Interface existente.** Usar a identidade do projeto e a terminologia de Configurações. Rótulos, erros e ajuda em português e inglês, teclado, foco visível, temas claro e escuro, movimento reduzido e leitura sem cortes. A prévia ilustra o recorte de configuração em português.

## Risks

- O modelo da reserva pode ter custo diferente. Expor a sequência antes de salvar e o motivo da troca depois. Evitar estimativas de preço ou promessas de qualidade.
- A lista pode mudar com a conta ou a versão da CLI. Separar uma falha temporária de uma escolha retirada. Oferecer nova consulta e manter o identificador original.
- Uma chamada demorada pode consumir todo o prazo compartilhado. Não reiniciar o relógio na reserva. Continuar pelas regras se o tempo acabar.
- Não executar um prompt para preencher a lista. Tratar nomes retornados como dados. Não registrar credenciais nem enviar arquivos do projeto. Preservar as proteções de cada análise.

## Identified gaps

A consulta local confirmou a descoberta de opções em 12/12/2026. Lista e execução ainda precisam ser validadas no mesmo contexto da aplicação. A disponibilidade anunciada não confirma o acesso futuro. A prévia usa dados de exemplo e não altera o Monitor instalado.

## Sources

### Source Inventory

| Source | Path | Type | Role | Fingerprint | Usage | Purpose |
|---|---|---|---|---|---|---|

Origem conversacional, sem pacote de arquivos do usuário. A conversa de 12/12/2026 pede selecionar modelo e effort ao escolher o harness. O pedido anterior está registrado em `.aioson/context/observations.json`, item OBS-feb35e. As recomendações de implementação desse registro são hipóteses em avaliação.

- Fluxo em uso em `src/routes/settings/+page.svelte`, `src/routes/settings/pressure/+page.svelte`, `src-tauri/src/settings/store.rs`, `src-tauri/src/ai/provider.rs`, `src-tauri/src/ai/service.rs` e `src-tauri/src/pressure/service.rs`.
- Testes de referência em `src/routes/settings/settings-page.test.ts`, `src-tauri/tests/ai_review.rs` e `src-tauri/tests/pressure_advisor.rs`.
- [Catálogo local e limites da verificação](../../../researchs/ai-model-selection/summary.md), [Codex](https://developers.openai.com/codex/app-server/#list-models-modellist), [modelos do Claude](https://code.claude.com/docs/en/agent-sdk/typescript#modelinfo) e [opções da CLI](https://code.claude.com/docs/en/cli-reference).

### Source Promise Map

| PROM | Source | Locator | Approved intent | State |
|---|---|---|---|---|
| PROM-001 | conversational | Pedido do dono de 12/12, seleção de harness | Escolher o modelo ao selecionar o provedor de IA do Monitor. | required |
| PROM-002 | conversational | Pedido do dono de 12/12, effort | Escolher o esforço de raciocínio compatível com o modelo e usá-lo no Monitor. | required |
| PROM-003 | conversational | Pedido anterior registrado em OBS-feb35e, seleção e atualização | Atualizar a lista de modelos de Claude Code e Codex para controlar o consumo. | required |

## Open questions

1. [testable] Decisão do dono em 12/12/2026. Quando o modelo principal escolhido falhar, verificar que uma reserva ligada sem modelo definido leva diretamente às regras locais, sem chamar a outra CLI. Com modelo definido na reserva, confirmar o uso da escolha dela dentro do prazo restante.
2. [testable] Com a escolha salva, a próxima revisão de disco e a próxima consulta da conselheira usam o mesmo par? Verificar também a troca de provedor, o prazo único, a remoção de um modelo e a reabertura do aplicativo.
3. [out-of-scope] Estimar preços, mudar permissões, automatizar a escolha pelo consumo, separar perfis por tarefa, incluir novos provedores e instalar ou atualizar CLIs pelo Monitor ficam fora desta entrega.
