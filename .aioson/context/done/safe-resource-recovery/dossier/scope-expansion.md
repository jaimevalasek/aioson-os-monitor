# Scope Expansion - Recuperação segura no Monitor

## Inputs and decision boundary

O briefing aprovado, as escolhas da primeira rodada aplicada e o protótipo de safe-resource-recovery delimitam o resultado. O estudo em .aioson/briefings/safe-resource-recovery/expansion-scout.md e as alternativas em solution-options.md registram as hipóteses anteriores. As duas notas do dono ampliam a descoberta no C: e preservam os limites de execução. Este registro auxilia a leitura do PRD.

## Product Options

| Momento | Valor e evidência | Custo | Faixa | Destino e autorização | Verificação |
|---|---|---|---|---|---|
| Receber uma explicação e marcar cada linha | Aproveita a lista atual | Transcrição manual em listas grandes | Alternativa simples | Superada pela comparação escolhida em F3 | Contar marcas incorretas |
| Conferir marcas, tamanho e ganho imediato | A pessoa vê que a quarentena ocupa espaço e pode voltar atrás | Invalidar a proposta a cada mudança | Core | Escolhida em F2, F3 e F5 | Filtrar dois projetos, desfazer, reabrir e conferir os IDs |
| Ver que o programa mais pesado escapou da regra | Permite explicar falta de efeito ao voltar | Medir o episódio e distinguir efeitos simultâneos | Core | Escolhida em F1 e F6 | Comparar pressão com e sem alvo |
| Delegar encerramentos ou novas limpezas recorrentes | Menos intervenções em tese | Risco de atingir trabalho ativo | Cut List | Excluída em F1 e F2 | Verificar que a atualização não concede permissões |
| Guardar conversas ou simular políticas históricas | Retomar investigações antigas | Privacidade e leituras incompletas | V2 | Adiada sem autorização | Rever somente se houver necessidade recorrente |

## Recommended Product Shape

A pessoa confere o conjunto real antes de agir. O Monitor conserva a autoridade sobre os alvos e preserva a informação mínima no chat conforme F4. Um relato por episódio distingue alívio medido de contenção. As descobertas adicionais entram em Revisão, com limites de acesso visíveis. As hipóteses de eficácia são verificações de entrega. Não há escolha de escopo em aberto.

## Operational Surface Map

| Objeto | Dono | Ciclo | Ações | Entrada | Vazio, erro e limites | Destino |
|---|---|---|---|---|---|---|
| Episódio | Monitor | Observado, tratado, encerrado | Consultar medições e recusas. Evento imutável | Saúde | Sem leitura ou alvo, explicar | CAP-episode |
| Política | Dono | Ativa ou pausada | Consultar, pausar e retomar. Preferência única | Saúde | Falha conserva estado salvo | CAP-relief |
| Pergunta | Dono | Nova, aguardando, respondida ou cancelada | Perguntar de novo, consultar evidência e limpar. Sem arquivo persistente | Revisão e Saúde | Sem IA, manter dados locais | CAP-chat e CAP-consult |
| Achado | Varredura | Encontrado, impedido ou elegível | Filtrar e inspecionar. Gerado pelo Monitor | Revisão | Sem acesso, sem remoção | CAP-discovery e CAP-assess |
| Marcas | Dono | Vigentes, propostas, aplicadas ou vencidas | Comparar, aplicar, desfazer e recalcular | Revisão | Incertos não ganham marca automática | CAP-selection |
| Lote | Dono e Monitor | Pendente, cancelado, parcial ou concluído | Confirmar, acompanhar e restaurar só o que estiver em quarentena | Revisão, Histórico e Quarentena | Conflitos preservam cópias | CAP-batch |

## Risks And Classification

Validar a queda sustentada sob carga comparável e a ausência de escolhas indevidas. A verificação por ferramenta, os processos assíncronos e o risco de perda de dados justificam classificar o conjunto completo. As alternativas adiadas não entram no cálculo.
