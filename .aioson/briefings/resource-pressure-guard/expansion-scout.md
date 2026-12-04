# Expansion Scout - Guardião de memória e CPU com modo ausente

## Why Scout
- Trigger: superfície operacional rica, com monitor em tempo real, automação por limiar, ações sobre processos com desfazer, modo ausente com autoridade ampliada, relatório, IA conselheira e configurações de proteção.
- Prior expansion artifacts found: nenhum para este slug. A feature irmã `c-drive-space-guard` tem `expansion-scout.md` próprio (lido só como referência; a linha "Limpeza automática agendada sem confirmação" estava na Cut List dela e foi reaberta pelo dono via R-02, só para o modo ausente).

## Possibility Map

| Candidate | User moment and mechanism | Before → after value | Evidence or hypothesis | Cost / downside | Bucket / disposition | Observable check |
|---|---|---|---|---|---|---|
| Relatório da ausência | Ao voltar, o dono abre um resumo com a linha do tempo de picos, as ações tomadas (com antes/depois), o espaço liberado e o que ficou esperando decisão | Antes: não sabe o que aconteceu de madrugada. Depois: confia no modo ausente e decide o pendente | Necessário para "tomar providência" (PROM-005) quando a notificação não foi vista | Armazenar episódios e ações | Recommended MVP | Depois de uma sessão ausente com pelo menos 1 ação, o relatório lista cada ação com horário, alvo e efeito |
| Gravador de voo | O app mantém em disco os últimos N minutos de amostras (sistema + top árvores). Depois de um travamento ou reinício, mostra o que subiu antes do congelamento | Antes: ninguém sabe o que travou a máquina. Depois: causa identificada e linha de base de travamentos | Hipótese; fecha a lacuna "sem linha de base" do briefing | Escrita periódica em disco (pequena) | Recommended MVP | Após reiniciar com o app em autostart, o painel oferece "o que aconteceu antes da última parada" com as árvores no pico |
| Nome reconhecível das árvores | Cada árvore aparece como "cargo build em aioson-play" e não como "node.exe pid 161268" | O dono decide em segundos o que frear ou matar | Evidência: 71 processos sob o Play, 11 `node` e 7 `claude` indistinguíveis no Gerenciador de Tarefas | Ler cwd/comando de outro processo (acesso limitado em alguns casos) | Core | Toda árvore mostra projeto + comando; processo sem acesso aparece como "sem detalhes (acesso negado)" |
| Desfazer por ação | Botão na notificação e no log: devolve a prioridade, desliga o Efficiency mode ou retoma uma pausa | Ações automáticas viram seguras de aceitar | R-04 pediu "com a opção de desfazer" | Rastrear o estado original por processo | Core | Clicar "Desfazer" devolve a prioridade original e o log registra a reversão |
| Lista "nunca tocar" | O dono marca processos, comandos ou projetos que o app não pode frear, pausar nem encerrar | Protege bancos, demos e sessões interativas | Evidência: 9 `postgres` e 2 `mysqld` sob o Play; encerrar banco pode corromper dados | Mais uma tela de configuração | Core (padrões embutidos) + Recommended MVP (edição) | Um processo na lista nunca aparece como alvo em nenhuma ação, automática ou da IA |
| Freio preventivo | Compiladores e test runners do Play passam para prioridade abaixo do normal assim que surgem, antes de qualquer pressão (herdado pelos filhos novos) | O Windows e o Play continuam responsivos durante builds; o pico de CPU deixa de travar a interface | Pesquisa: prioridade BELOW_NORMAL é herdada por filhos novos | Builds podem ficar um pouco mais lentos se houver disputa com apps em primeiro plano | Optional V1 (pergunta 14) | Com o freio ligado, um `cargo build` iniciado pelo Play aparece com prioridade abaixo do normal e os `rustc` filhos também |
| Notificação remota | No modo ausente, os episódios críticos e as pendências vão para o celular (ntfy, Telegram ou e-mail) | O "tomar providência" passa a funcionar fora de casa | Hipótese ligada a PROM-005 + "ir dormir ou passear" | Integração externa, credencial, privacidade | V2 / Later (pergunta 9) | — |
| Teto de CPU por job object | Filhos do Play entram num job com teto de CPU configurável | Pico de CPU nunca satura os 16 threads | Pesquisa: `JOBOBJECT_CPU_RATE_CONTROL_INFORMATION` (Windows 8+) | Aninhamento pode falhar; builds mais lentos | Optional V1 (Opção B como complemento) | Com o teto em 75%, a CPU total sob build do Play não passa de ~75% por mais de um intervalo |
| Guia de prevenção | Card que sugere `CARGO_BUILD_JOBS` global, workers do Playwright e revisão do `.wslconfig`, mostrando os valores atuais | Reduz a frequência de episódios | Evidência: o dono já aplicou `jobs = 4` e `memory=6GB` na mão | Só guia, não aplica | Optional V1 | O card mostra os valores atuais lidos da máquina e o ganho esperado |
| "Esquecidos" por porta | Dev servers que escutam uma porta sem árvore viva do Play aparecem como esquecidos | Libera RAM de servidores antigos | Hipótese; depende da pergunta 5 | Falso positivo em servidor iniciado à mão | Recommended MVP (com confirmação no modo presente) | Um `vite` sem pai vivo do Play aparece como "esquecido" com a porta |
| Fila de trabalhos pesados | Limitar N builds/testes simultâneos suspendendo os excedentes | Elimina a causa (concorrência) | Opção C | Pausa pode quebrar o harness | V2 / Later (depende da pergunta 4) | — |
| Encerrar o trabalho ativo sozinho | — | — | Contradiz R-01 | — | Cut List | — |
| IA com shell agindo livremente | — | — | Contradiz R-03 | — | Cut List | — |
| Trim de working set como "alívio" | — | Pesquisa: não libera memória comprometida; as páginas voltam | — | Ilusão de alívio, mais paginação | Cut List | — |

## Operational Surface Map

| Object | Parent / owner | Lifecycle states | Required actions | Management surface | Empty / error states | Bucket |
|---|---|---|---|---|---|---|
| Amostra de pressão | Monitor | gerada → expirada (janela) | ver atual; ver últimos minutos | bandeja + gráfico curto no painel | primeira execução sem dados; leitura falhou | Core (gerada, sem CRUD) |
| Episódio de pressão | Monitor | aberto (atenção/crítico) → resolvido | ver linha do tempo e ações | log / relatório | nenhum episódio | Core (gerado, sem CRUD) |
| Árvore de trabalho do Play | Play (observada) | rodando, freada, pausada, encerrada, protegida | listar, detalhar, frear/soltar, pausar/retomar, encerrar (confirmação), proteger | painel "Saúde" | Play fechado; acesso negado; processo saiu durante a ação | Core |
| Ação de alívio | Episódio | aplicada, revertida, falhou, bloqueada (protegida/fora da autoridade) | ver, desfazer (se reversível) | notificação + log | falha com motivo por item | Core |
| Recomendação da IA | Episódio | recebida, aplicada, descartada (inválida ou fora da autoridade) | ver ações e explicação | log | IA indisponível ou timeout → só regras | Recommended MVP |
| Sessão do modo ausente | Dono | ligada, encerrada (manual, duração ou retorno) | ligar com duração, desligar, ver relatório | bandeja + painel + relatório | relatório vazio ("nada aconteceu enquanto você estava fora") | Core |
| Limiares e políticas | Dono | padrão, personalizado | editar, restaurar padrão | configurações | valor inválido (validação) | Core |
| Lista "nunca tocar" | Dono | itens embutidos + itens do dono | adicionar, remover, ver embutidos (não removíveis) | configurações | só embutidos | Core (embutidos) / Recommended MVP (edição) |
| Limpeza automática do modo ausente | Sessão ausente + catálogo da `c-drive-space-guard` | executada, parcial, falhou | ver no relatório e no histórico de limpezas | relatório + histórico existente | nada regenerável a limpar; item em uso pulado | Core (R-02) |

## Missing Management Surfaces

- A edição da lista "nunca tocar" precisa de um lugar nas configurações: sem ela, a única defesa contra um falso "órfão" é desligar o modo automático.
- O relatório da ausência precisa continuar acessível depois de fechado (último relatório pelo menos). Senão o "tomar providência" depende de ver a notificação na hora.
- Os limiares precisam de "restaurar padrão", porque um valor ruim (CPU 50%) gera fadiga de alertas.

## Likely MVP Shape

- Core: medição e estados; árvores nomeadas; degrau 1 automático com desfazer; degraus 2 e 3 com confirmação no modo presente; modo ausente com degraus 1 a 3 e limpeza do regenerável; notificação por episódio; log; lista "nunca tocar" embutida.
- Recommended MVP: relatório da ausência; gravador de voo; IA conselheira com lista fechada; edição da lista "nunca tocar"; detecção de esquecidos por porta.
- Not enough evidence yet: pausa automática no modo ausente (pergunta 4); limiar de CPU (pergunta 2); métrica de memória (pergunta 3).

## Discussion Questions

- [decision-required] Notificação remota entra no MVP, em V2 ou não entra? (pergunta 9 do briefing)
- [decision-required] Freio preventivo ligado por padrão? (pergunta 14)
- [decision-required] Bancos gerenciados pelo Play entram protegidos por padrão? (pergunta 13)
- [testable] Suspender um build sob um agente quebra o harness? (pergunta 4)
- [research-able] Detecção segura de órfãos e esquecidos. (pergunta 5)

## Do Not Pull Into MVP Yet

- Fila de trabalhos pesados (Opção C), até a pergunta 4 ser respondida.
- Integração com o Play para nomear árvores por agente e feature.
- Teto de commit por job object: transforma pressão em builds quebrados.

## Recommendation

Proceed to product definition? **Only after questions.** As perguntas 1, 4 e 9 mudam a forma do modo ausente. As demais têm padrão sugerido e podem ser fechadas pelo @product.
