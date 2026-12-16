# Expansion Scout - Recuperar recursos sem perder trabalho

## Why Scout

O pedido combina uso recorrente em segundo plano com uma decisão delicada no primeiro plano. Quem pergunta sobre arquivos precisa conseguir conferir o que vai sair. Quem deixa o Monitor trabalhar sozinho precisa conseguir entender o que aconteceu ao voltar. Não havia exploração anterior para esta proposta.

## Possibility Map

| Candidato | Momento e mecanismo | Ganho esperado | Evidência e confiança | Custo ou limite | Faixa sugerida | Como observar |
|---|---|---|---|---|---|---|
| Conversar sobre a seleção real | Anexar à pergunta o conjunto que seguiria para a confirmação. Devolver uma justificativa por grupo e exceções por item | Evita copiar caminhos ou adivinhar se um item oculto entra no lote | Pedido direto e filtro em review/+page.svelte. Alta | Listas grandes podem exceder o limite da análise | Essencial | Filtrar uma seleção e comparar a contagem do chat com o lote |
| Aplicar apenas o que compensa | Mostrar a diferença entre manter e retirar marcas, tamanho estimado e custo para voltar a trabalhar | Transforma uma resposta em uma escolha conferível | Pedido de ajuda na escolha. Alta para a necessidade, média para este formato | Exige conservar a seleção original e expirar propostas | Recomendado | Reverter a sugestão antes do lote e recuperar as marcas ainda válidas |
| Explicar por que o alívio parou | Mostrar pressão observada, ações, efeito posterior e maior consumidor que ficou fora das regras | Distingue falta de alvo de uma intervenção sem efeito | Hipótese a partir da escada e das árvores de trabalho. Média | Outras tarefas também alteram a leitura | Recomendado | Simular consumo fora do Play e conferir se o relato explica o limite |
| Simular uma regra antes de ativar | Reaplicar uma política candidata a episódios com evidência suficiente | Mostra quanta intervenção adicional ela permitiria | Hipótese de confiança baixa | Histórico incompleto não permite estimar RAM que teria sido liberada | Posterior | Listar só alvos que teriam sido elegíveis e lacunas da simulação |

## Experience Map

| Momento | Ação | Resposta | Falha e recuperação | Base | Faixa | Verificação |
|---|---|---|---|---|---|---|
| Primeira visita | Abrir a conversa sem itens | Oferecer ajuda sobre pressão ou seleção de candidatos | Sem varredura, oferecer analisar o disco | Hipótese | Essencial | Nenhuma exclusão disponível |
| Revisão | Perguntar se pode limpar e depois perguntar “e se eu estiver sem internet?” | Reavaliar o custo das dependências do mesmo projeto | Sem dados de reinstalação, retirar a sugestão e explicar | Pedido e hipótese de interação | Essencial | A segunda resposta identifica o mesmo item |
| Interrupção | Mudar filtro ou projeto enquanto a IA responde | Marcar análise anterior como desatualizada | Refazer só a análise com o conjunto novo | Comportamento atual da Revisão | Essencial | Resposta atrasada não altera marcas ou modal |
| Retorno | Conferir uma noite com pressão | Separar o que foi feito, ignorado e medido | Sem leitura final, mostrar resultado desconhecido | Hipótese | Recomendado | Nenhum ganho inventado |

## Operational Surface Map

| Objeto | Responsável | Estados | Ações necessárias | Onde | Vazio ou erro | Faixa |
|---|---|---|---|---|---|---|
| Conversa temporária | Pessoa na janela | Nova, consultando, respondida, expirada | Iniciar, continuar, cancelar, limpar e repetir pergunta. Sem arquivo ou restauração na hipótese temporária | Painel junto à tarefa | Exibir alternativa por regras se o harness falhar | Essencial |
| Seleção e proposta | Pessoa na Revisão | Atual, sugerida, ajustada, vencida | Ver diferenças, aceitar ou descartar, desfazer marcas, confirmar pelo lote. Gerada de novo se expirar | Lista e confirmação existentes | Explicar itens sem evidência ou fora do filtro | Essencial |
| Limites de automação | Dono da máquina | Desligados, ativos, pausados | Consultar, configurar, suspender, revogar e restaurar padrões. Sem arquivo separado | Configurações e acesso pelo painel | Manter preferências antigas se a validação falhar | Essencial |
| Episódio e resultado | Núcleo do Monitor | Em curso, aliviado, sem ação, parcial | Consultar a sequência e o efeito. Eventos observados não são editáveis | Saúde e histórico de limpeza | Indicar ausência de medição ou bloqueio | Recomendado |

## Missing Management Surfaces

A preferência de IA já existe. Faltam a conversa vinculada à seleção, a comparação antes de aplicar marcas e uma forma de entender o que a nova autonomia permite. A associação com um episódio precisa sobreviver ao fechamento do painel sem depender de guardar o texto da conversa.

## Likely MVP Shape

O núcleo combina uma conversa com consultas internas limitadas e alívio mensurável pela política local. Vale experimentar primeiro a comparação de marcas e o relato do episódio. Falta evidência de valor para um histórico permanente de chats ou simulador de políticas.

## Discussion Questions

- [decision-required] Que novas ações a pessoa aceita delegar quando está presente?
- [research-able] Que dados já disponíveis sustentam a distinção entre cópia regenerável e alteração local?
- [testable] A pessoa consegue apontar o que ficaria de fora e explicar por quê antes de confirmar?

## Do Not Pull Into MVP Yet

Adiar simulador e histórico persistente. Excluir execução de texto livre como comando e ampliação implícita de permissões.

## Recommendation

Levar a proposta ao refinamento. Antes de fechar escopo, validar a autonomia e demonstrar com um caso misto que o chat ajuda a decidir.
