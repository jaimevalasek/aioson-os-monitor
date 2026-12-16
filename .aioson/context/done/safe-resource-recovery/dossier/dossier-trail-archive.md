# Agent Trail archive — safe-resource-recovery

Older entries moved from dossier.md as it grew, verbatim, oldest first.

## Agent Trail

<!-- sha256:ac54d5fa7ef07036a4491c70891b212a5fd1f4b9e7e17d6fd2adcc50378ba88c -->
**2026-12-13T01:07:36.330Z** | @briefing | _Agent Trail_

Briefing com três temas, seis riscos e três questões. Autonomia adicional em aberto.

<!-- sha256:83d0ae8d6ef442c9094a897f7def39ec200726a900e568940d2f5887ac5161be -->
**2026-12-13T02:20:16.681Z** | @product | _Agent Trail_

PRD em .aioson/context/prd-safe-resource-recovery.md com alívio de RAM medido, episódio, descoberta no C:, chat, consulta, avaliação, seleção e lote. A comparação de marcas preserva a decisão humana. Sem novas exclusões automáticas ou encerramentos. Seis promessas cobertas e 30 critérios.

<!-- sha256:991c2d37cf2b5a5e8849e2fafe92bdc9df74c4ede169ff07e88fc9bd82adf2e7 -->
**2026-12-13T02:33:34.773Z** | @sheldon | _Agent Trail_

PRD aprovado com 34 critérios. A comparação expira após mudanças na seleção e não substitui a proposta manual. Mantida a régua conservadora do protótipo com transferência para outro volume e medição separada. Histórico persistente do chat adiado. Resta demonstrar a devolução sustentada de RAM no Windows com o trabalho utilizável.

<!-- sha256:59f6babcdad7dd8bb063141dbd1f9166346bce623f09f29ae8b77f0544988279 -->
**2026-12-13T02:49:41.415Z** | @planner | _Code Map_

Plano em .aioson/context/implementation-plan-safe-resource-recovery.md. Um único DEV. A entrada em src-tauri/src/lib.rs liga Saúde e Revisão aos serviços de pressão, varredura, IA e lote. Cinco etapas cobrem prova de RAM, descoberta manual, chat, comparação e confirmação com recuperação. Playwright usa o binário de release. A prova em consumidor real segue aberta para execução.

<!-- sha256:57f0950340cef909b3f6e4393bdda43d3127b489cfeb5873b740d17a807a2f5e -->
**2026-12-13T02:53:44.288Z** | @dev | _Agent Trail_

Phase 1 preflight: CAP-relief, CAP-episode / AC-SR-01 a 07 e 31. Caminhos da fase 1 conforme plano em src-tauri/src/pressure/{config,settings_service,service,reading,ladder,mod,cooperative,episode,recovery}.rs, lib.rs, pressure_recovery.rs, src/lib/{pressure,pressure-settings}.ts, RecoveryEpisode.svelte, health e testes, locales, harness-contract e e2e/resource-recovery. Complementos técnicos: adaptador opt-in integrations/pillow_idle.py para a operação nativa, fixture de PressureView em pressure_ladder.rs. Verificar identidade, permissão, repetição e reversão via cargo test pressure_recovery/classify/ladder, Vitest health e WebView2 de release com perfil isolado e controle.

<!-- sha256:f1814f929ec992bc71026e7df398438e94f1d47c9810983b936cb620b0250a09 -->
**2026-12-13T03:17:41.645Z** | @dev | _Agent Trail_

Etapa 1 em verificação. AC-SR-01 a 07, 31. Reutilizado GetProcessTimes em pressure/control.rs, com identificação completa no nome dos eventos locais. Adaptador opcional integrations/pillow_idle.py documentado em integrations/README.md para CPython 3.12.2 x64 e Pillow 12.3.0. Sem deps para o Monitor. Em falta de oferta ativa o Monitor recusa. Testado cache vazio, versão divergente, pedido ausente, proteção de membro, PID trocado, pausa e lacunas. Primeira comparação em runtime/first-run: 103 blocos descartados, hash e redimensionamento preservados. Ganho físico de 1588621312 bytes na primeira amostra, menos 97071104 bytes aos 60 s ante a base. Crescimento fora do alcance de 2548457472 bytes. Controle mais 3362816 e menos 160862208 bytes. Não aceito como prova sustentada. A interface passou a explicitar essa variação e alinhar as colunas. npm run check (0 erros/avisos), npm run test (322/322), cargo test --manifest-path src-tauri/Cargo.toml --test pressure_recovery --test pressure_classify --test pressure_ladder --test pressure_config (84/84 em execução quente após a interferência conhecida de OBS-7a6acc em ping). Identificador de release alternado em .aioson/plans/safe-resource-recovery/release-check.json só para isolar a instância instalada, teste usa raiz de processos descartável e não altera as opções do dono.

<!-- sha256:11f318f2c762092876cd0243d06acab29756f671e6738a58087bc731a0f90d11 -->
**2026-12-13T03:25:58.771Z** | @dev | _Agent Trail_

Fase 1 implementada nos caminhos do preflight e em src-tauri/src/pressure/control.rs. CAP-relief e CAP-episode AC-SR-01 a 07 e 31. AC-SR-05 tem complemento de cancelamento do chat na fase 3. npm run check e npm run test (322/322), Rust 84/84, rules:check sem bloqueios. aioson harness:check . --feature=safe-resource-recovery --timeout=1200000 (saída 0, quatro verificações executáveis aprovadas, CDP 9476). Release SHA-256 4D89C8C10ABA7B167D06F91FF6FD6AED0145F9F6CA8387F7AF70B35AD9DEEE02. Saúde no WebView2: cancelar e confirmar preferência, reinício sem IA, retorno ao episódio e conferência visual. Experimento com árvore isolada, limiares 50/51/99 no perfil descartável, freio ativo nos dois braços, carga real Pillow 12.3.0 em CPython 3.12.2. Controle 47232 manteve 103 blocos com variações +31903744 e +2146304 bytes de RAM disponível. Trabalho 42352-1797132265 devolveu os 103 blocos, +1683877888 e +2097901568 bytes após 2009 ms e 60268 ms. Uso externo caiu 455811072 bytes, sem atribuir todo o ganho à ação. Hash e novo redimensionamento conferidos nos dois processos vivos. Séries e capturas em .aioson/context/features/safe-resource-recovery/runtime/{control,release}.{json,png}. Passagem exata 82→83 e desfazer ao crítico cobertos em Rust. Análise visual estática global alerta para precisão e fontes, mas WebView2 confirmou Inter e JetBrains Mono, sem estouro no componente. confirm() é função local preexistente em SessionNoticeSection, aqui usa ConfirmModal. A instância instalada permanece intacta.

<!-- sha256:2c2e3e09ee24dd8d479a9218ca3727d522c10b082f8a2fa2159e29bb1fead67b -->
**2026-12-13T03:25:59.117Z** | @dev | _Agent Trail_

Phase 1 closed; next: phase 2. Decisions not on disk: O ensaio comparativo e a integração opcional estão registrados no dossiê e em integrations/README.md. Não fechar o Monitor instalado. O harness roda o build com identificador isolado e dura cerca de 8 minutos. Manter a sequência de cinco etapas.

<!-- sha256:0b2d94f488ff5cb8b7ea129b7faca808ef9f5c8f02ed5f4360925c73d2e41200 -->
**2026-12-13T03:28:05.180Z** | @dev | _Agent Trail_

Phase 2 preflight: CAP-discovery AC-SR-08/09/10. Write paths src-tauri/src/scan/{mod,catalog_extended,residues}.rs, src-tauri/src/batch/{mod,revalidate}.rs, src-tauri/tests/residue_scan.rs, src/lib/{api,review,review.test}.ts, src/lib/components/Candidate{List,Detail}.svelte, src/routes/review/+page.svelte, locales/{pt-BR,en}.json. Cargo residue_scan, scan_rules_extended, pressure_autoclean e Vitest review. WebView2 release isolado, Analisar agora → start_scan → revisão. Verificar componentes e identidade antes de agir, pular e informar falha, manter IDs anteriores.

<!-- sha256:cba6303a019080c573b968da523d87e0f952613efb43e3196df044780bf5c101 -->
**2026-12-13T03:39:30.234Z** | @dev | _Agent Trail_

Fase 2 CAP-discovery AC-SR-08/09/10, PROM-004 F2 keep-rules. Caminhos do preflight e src/routes/review/review-page.test.ts para distinguir análise vazia de incompleta. Antes da mudança o teste das três amostras falhou e o teste de junção trouxe zero. Agora npm _logs com _cacache, .rustup/downloads com settings.toml e Mozilla Firefox/updates/backup-update.log com firefox.exe aparecem só para revisão manual e quarentena. Sem marcador ficam protegidos. Rust cargo test --manifest-path src-tauri/Cargo.toml --test residue_scan --test scan_rules_extended --test pressure_autoclean --test scan_rules 64 aprovados, 1 ignorado de máquina real. Corte exato e 1 ms, datas, junção, ACL, sobreposição, hard link, troca de identidade, marcador ausente e disco crítico com preferência ligada e desligada. npm run test 324/324, revisão 32/32, npm run check sem diagnósticos. Clippy e rules:check sem bloqueios, alertas anteriores em ladder.rs e lib.rs. Build com release-check.json SHA256 AAF1E383031ACBCF0D350228815C5A5EE27DEBAC83E6215285104182CB70A4A0. WebView2 CDP 9484 com ProgramW6432 e ProgramFiles isolados, sem IA ou limpeza automática. Analisar agora → start_scan → relatório e detalhe com três amostras de 1024 bytes, 40 dias, corte 14 dias. Selecionar recomendados preservou as três desmarcadas. Nova análise rejeitou raiz AppData, junção e acesso negado e protegeu origem incerta. Evidência em runtime/residues.png e runtime/residues-incomplete.png. Sem executar limpeza. Instância instalada preservada.

<!-- sha256:2aaf67556cfa65840c6e3fc6601173df069a63e98f01c076a1bd2b79b0031d3b -->
**2026-12-13T03:39:30.612Z** | @dev | _Agent Trail_

Phase 2 closed; next: phase 3. Decisions not on disk: No smoke Windows, definir ProgramW6432 junto com ProgramFiles no perfil descartável. Não fechar a instância instalada. Usar release-check.json.

<!-- sha256:b7604f4a5df7e1788f1c02e6ee4605f4a04bb172c04955e20d56f05d11bba5f7 -->
**2026-12-13T03:41:03.580Z** | @dev | _Agent Trail_

Phase 3 preflight: CAP-chat/consult/assess AC-SR-05,11 a 22,32. src-tauri/src/{lib,ai/{mod,chat,chat_payload,consult,assessment},scan/{mod,evidence},batch/mod,pressure/service,settings/service}.rs, src-tauri/tests/{consultation,monitor_chat}.rs, src/lib/{api,monitor-chat,monitor-chat.test}.ts, src/lib/components/{MonitorChat,CandidateDetail}.svelte, src/routes/{review,health,settings}/+page.svelte e locales/{en,pt-BR}.json. Cargo consultation, monitor_chat, ai_review, pressure_advisor, scan_rules, Vitest chat, health, review. Release isolado → chat → IPC e CLI sem ferramentas → resposta datada, cancelar, trocar, conferir telas. Validar IDs e limites, cancelar ao invalidar e preservar lote.

<!-- sha256:6b15441bd5257749a39f8c279b18160c631f4aff4536cd278ce6c517857b78a8 -->
**2026-12-13T04:08:28.351Z** | @dev | _Agent Trail_

Fase 3 CAP-chat/consult/assess AC-SR-05,11 a 22,32 implementados nos caminhos do preflight. Conversa temporária por tela, dois retornos de consultas tipadas, simulação pura sem tocar proposta, limites de 150 itens/40000 caracteres e prazo único, bloqueio por emergência, recusa de escrita/IDs e reavaliação local. Exibe indício de versões pela presença do arquivo de travamento do gerenciador, sem enviar conteúdo. npm run check limpo, npm run test 328/328. Cargo monitor_chat (3), consultation (9), ai_review (34), pressure_advisor (23), scan_rules (29) verdes, 4 ignorados. Teste de tempo AC17 excedeu 5 s em uma repetição concorrente e passou em série sem mudar o limite. Clippy e rules:check sem bloqueios, alertas já registrados sobre ladder.rs e run. Release isolado com release-check.json SHA256 08C6973AE6A2656F2EFA5E09BCD7916AC4E1C1B5D6BCAB77700194CA280D433E. WebView2 CDP 9487 → Analisar agora sem IA → marcar só node_modules sintético → Trocar e salvar Claude com reserva Codex. Claude ausente do PATH isolado. Cancelar, perguntar de novo, Codex real consultou atividade na primeira rodada e reconstrução na segunda, arquivo package-lock.json e revisão manual. Sem internet mudou para manter. Seleção intacta. Saúde com Codex principal respondeu duas vezes indicando ausência de episódio, consulta de pressão e leituras às 01:07:36 e 01:07:48. Intervalos observados de 2000 a 2015 ms. Episódio sintético e emergência nos testes. Recolher/reabrir na bandeja preservou turnos. Limpar recusado e confirmado, desligar IA e retornar à Revisão preservaram marcas e conversa separada. Ajuste de sobreposição confirmado por retângulos a 980 px em inglês claro e inspeção a 1280 em pt-BR escuro. Capturas locais runtime/chat-{review,offline,narrow,narrow-gate,health}.png. Nenhum lote executado.

<!-- sha256:1d06f0830de2159c976beead0a7ef5c51f4a3a07c9ce87ee0f35ad5b33986be2 -->
**2026-12-13T04:08:28.827Z** | @dev | _Agent Trail_

Phase 3 closed; next: phase 4. Decisions not on disk: Para smoke com Codex real, analisar primeiro sem IA em perfil descartável, marcar apenas a amostra, trocar a ferramenta pelas configurações e aguardar a rota carregar antes de verificar a conversa. Preservar o Monitor instalado. Usar release-check.json.

<!-- sha256:aebf0460af7b85b2f5f38deceb94b4e04dbae45b3ffe20f49cc051fc7c46516c -->
**2026-12-13T04:10:50.823Z** | @dev | _Agent Trail_

Phase 4 preflight: CAP-selection AC-SR-23,24,25,26,33 (F3 compare). src/lib/{app-state,review,selection-comparison,api,monitor-chat}.ts, src/lib/components/{SelectionComparison,MonitorChat}.svelte, src/routes/review/{+page.svelte,selection-comparison.test.ts}, locales/{pt-BR,en}.json, src-tauri/src/{lib,ai/{mod,chat,comparison}}.rs e src-tauri/tests/consultation.rs. O chat e o IPC da fase 3 possuem o turno e os sinais, por isso a ligação passa por eles. Vitest review e monitor-chat, Cargo consultation, check, release isolado em WebView2. Verificar filtros, projeção direta, recusa, aceite parcial, desfazer, foco e concorrência. Na invalidação manter marcas, preservar modal e orientar nova pergunta.

<!-- sha256:337e1a362e156a79cc251ea41ccd1bf47c69f2f8fc31a305180f11df534fa763 -->
**2026-12-13T04:33:51.688Z** | @dev | _Agent Trail_

Fase 4 CAP-selection PROM-005 F3 compare, AC-SR-23 a 26 e 33. Caminhos do preflight e src-tauri/src/scan/evidence.rs (igualdade dos sinais). Integração em chat.rs, api.ts, monitor-chat.ts e MonitorChat.svelte necessária porque a fase 3 detém o turno e o IPC. IDs externos não são aceitos. Inclusões manuais aparecem separadas após nova pergunta. A revisão persistente no store invalida até mudanças revertidas. Comparação do núcleo por turno, relatório, proteção, preferências e evidências. Desfazer só das retiradas aceitas e ainda válidas. Reutilizado o desconto de hard links do scanner. npm run check (0, 0 errors and 0 warnings), npm run test -- src/routes/review src/lib/review.test.ts src/lib/monitor-chat.test.ts (0, 46 passed), npm run test -- --maxWorkers=2 (0, 338 passed). A régua antes indicava 23,9, agora 19,1 com ou sem 4,8 em quarentena. cargo test --manifest-path src-tauri/Cargo.toml --test consultation --test monitor_chat (0, 11 + 3 passed), com hard link real e invalidação por atividade, proteção e consumo. Clippy e rules:check --changed (0, RULES=OK), só avisos prévios em ladder.rs e run. npm run tauri build -- --no-bundle --config .aioson/plans/safe-resource-recovery/release-check.json (0, Built application at src-tauri/target/release/aioson-os-monitor.exe) SHA256 F8F83650DA54E4684EC832FE84C76C0E93E85A2BBC481449DFBC96FAA7B0D88B. WebView2 em perfil isolado, análise sem IA seguida de Trocar para Codex real. Prévia alpha 1 item 1 MB e sample 3 itens 6 MB. Filtro alterado e restaurado cancelou a pergunta. Comparar → Esc com retorno de foco e sem sobreposição a 1280 e 980 px. Aceitar duas retiradas deixou 1 item de 2 MB, desfazer recuperou 3 de 6 MB. Após sair e voltar, alterar um arquivo recusou o aceite. Nenhum lote iniciado pela comparação. Confirmação manual independente consumiu só alpha sintético, proposta expirada e duas marcas preservadas. Evidências em runtime/comparison-{1280,980,expired}.png. Instância instalada preservada. O ambiente impediu a remoção de pastas temporárias dos dois primeiros ensaios que falharam na inicialização.

<!-- sha256:58aee1c45af4b5221e911d0c99d1f7d024d98b431997f5504a59e55e8ab2e396 -->
**2026-12-13T04:34:00.386Z** | @dev | _Agent Trail_

Phase 4 closed; next: phase 5. Decisions not on disk: Para WebView2 no perfil descartável defina APPDATA e LOCALAPPDATA como subpastas AppData/Roaming e AppData/Local de USERPROFILE e crie ambas antes de iniciar. Preserve o Monitor instalado, use release-check.json. No modal confirmar a sobreposição com elementFromPoint após a animação.

<!-- sha256:3668ea2b7a3545a8801dd27ec1539540aa42ab95ca5b15934ade57ca086df6fa -->
**2026-12-13T04:36:55.396Z** | @dev | _Agent Trail_

Phase 5 preflight: CAP-batch AC-SR-27/28/29/30/34, F2 keep-rules e F5 explain, PROM-004/006. Write paths src-tauri/src/monitor/disk.rs, src-tauri/src/settings/validate.rs, src-tauri/src/history.rs, src-tauri/src/quarantine/transfer.rs, src-tauri/src/quarantine/restore.rs, src-tauri/tests/settings_store.rs, src-tauri/tests/batch_execution.rs, src-tauri/tests/quarantine_flow.rs, tests/e2e/release-app.ts, src-tauri/src/batch/mod.rs, src-tauri/src/batch/service.rs, src-tauri/src/batch/revalidate.rs, src-tauri/src/batch/executor.rs, src/lib/batch.ts, src/lib/components/ConfirmModal.svelte, src/lib/components/BatchSummary.svelte, src/routes/history/+page.svelte, src/routes/quarantine/+page.svelte, locales/pt-BR.json, locales/en.json, src/routes/review/+page.svelte, src-tauri/tests/recovery_batch.rs, src/lib/recovery-batch.test.ts, tests/e2e/recovery-review.spec.ts, src-tauri/src/scan/mod.rs e walker.rs para identidade na análise, src-tauri/src/batch/journal.rs para retomada, src/routes/batch/+page.svelte para o resultado real. Code Map vazio, três testes novos previstos. Focused check cargo test --manifest-path src-tauri/Cargo.toml --test recovery_batch --test batch_execution --test quarantine_flow e Vitest recovery-batch. Smoke release WebView2 isolado em C: e D:, cancelar, confirmar uma vez, preservar entradas em uso/alteradas, medir as duas leituras, localizar e restaurar a cópia. Em erro preservar origem ou cópia retida e não repetir pendentes.

<!-- sha256:1cbce95f3431030253a170a8bef66c8607aee3903b2875f5e83da92c9f1ced38 -->
**2026-12-13T05:09:56.634Z** | @dev | _Agent Trail_

Fase 5, CAP-batch, AC-SR-27 a 30 e 34, PROM-004 e 006. Além dos caminhos de implementação previstos, src-tauri/src/app_state.rs consome somente a proposta exibida. src-tauri/src/scan/mod.rs, walker.rs, evidence.rs, locations.rs e catalog_extended.rs registram a identidade original e os sinais de uso. src-tauri/src/batch/journal.rs registra o subconjunto elegível e o volume transferido. src-tauri/src/quarantine/mod.rs, restore.rs e transfer.rs preservam origem ou cópia recuperável. src/routes/batch/+page.svelte mostra a medição após o lote porque BatchSummary.svelte é o conteúdo da proposta. Testes adicionais em src-tauri/tests/common/mod.rs, batch_execution.rs, quarantine_flow.rs, src/routes/history/history-page.test.ts e tests/e2e/smoke.spec.ts e i18n.spec.ts. A injeção de bloqueio passou para o passo de remoção para distinguir falha durante a ação de uso detectado antes de começar. Os testes de reinício usam identidade real do volume e do arquivo. Verificação focada de Rust 62/62 e da interface 11/11. Svelte sem diagnósticos, Vitest 341, Rust 443 e 5 ignorados, com prioridade normal no lançador dos testes pela herança da prioridade do Play. Clippy mantém o aviso anterior em pressure/ladder.rs. Regras sem HIGH. Auditoria passou nos 34 critérios. As limitações da análise estática de assert_eq! e lock<T> são descritas em OBS-15cc9f. O WebView2 confirmou Inter Variable e JetBrains Mono Variable carregadas por +layout.svelte e o modal do sistema de design. O verificador visual ainda sinaliza o espaçamento global e a função local confirm de SessionNoticeSection.svelte.

<!-- sha256:692465f6ccc9793330c414b9210ebacc204f33ae04f06051b5b04f22f4aa6768 -->
**2026-12-13T06:01:05.905Z** | @dev | _Agent Trail_

Fase 5 implementada e verificada em src-tauri/target/release/aioson-os-monitor.exe, SHA256 1D3A0941C9024F2F0F959CAA6D650383E730B6586876274B4925770E3BAA0068, release-check.json, sem fechar o instalado. Protótipo atual .aioson/briefings/safe-resource-recovery/prototype.html. Painel → Analisar agora → Revisão → lote misto, Esc devolve foco, sim com IA desligada ou indisponível não confirma, clique duplo produz uma entrada. O IPC preserva arquivo alterado e projeto reaberto, mantém o ocioso elegível e transfere para D: na amostra descartável. Resumo e Histórico coincidem com a diferença assinada das leituras. Histórico → cópia pendente → Quarentena → cancelar, conflito sem sobrescrever, restaurar e retirar o vínculo. WebView2 980 e 1460, pt-BR e en, temas escuro e claro, caminhos longos e fontes conferidos. Capturas e medições em .aioson/context/features/safe-resource-recovery/runtime/phase-5/. Os demais fluxos retomam as evidências das fases 1 a 4. Na release final npm run e2e com resource-recovery.spec.ts e recovery-review.spec.ts passou 4/4. Pillow manteve o hash e o trabalho ativo. Variação de RAM aos 60 s de 2526273536 bytes ante 239026176 no controle. Harness de 4/4 verificações executáveis aprovado. Regras sem HIGH, auditoria estrita passou, npm run check sem avisos.

<!-- sha256:34a5d9617fd5772e56937ffa724432dda8982c1b8c09b2992165d2451d0bf477 -->
**2026-12-13T06:01:06.169Z** | @dev | _Agent Trail_

Ressalvas para QA. npm run e2e com saída própria para preservar o diretório compartilhado registrou 30 passados, 12 falhos e 3 pulados. Resultado agregado após repetições focadas de todos os que falharam foi 40 passados, 2 falhos e 3 pulados. Em tests/e2e/release-app.ts compartilhei o perfil descartável de catálogo e em smoke.spec.ts coloquei o perfil fora da raiz de projetos, pois AppData dentro da raiz é recusado pela regra 14. Interrompi as instâncias isoladas ainda presas no perfil antigo. Na repetição passaram os sete casos de projetos, inclusive a régua em 3 MB estimados e sem remoção direta com só quarentena. Em pressure.spec.ts repeti seis cenários com a carga de controle Pillow e os limites originais. Passaram limpeza automática, pausa, ausência e Codex. Falharam a restauração da prioridade do cargo sintético na linha 415 e a resposta externa de Claude Code na linha 763. A CLI informou loggedIn false. Mantive o Monitor instalado e as credenciais inalterados. Os três pulados são a leitura abaixo do limiar no teste de seleção de modelos e dois opt-ins de varredura e IA reais. Sem mudanças nos testes de pressão. O QA deve verificar esses riscos de forma independente. O plano de verificação indica só QA.

<!-- sha256:c6801f96e808874159c92449ccdee0c479d15f59e99105abeea3785217cc79c5 -->
**2026-12-13T06:38:45.300Z** | @dev | _Agent Trail_

Atualização da evidência final. O contrato em .aioson/plans/safe-resource-recovery/harness-contract.json agora executa npm run check em C1 e ambos os arquivos de release em RG-smoke, conforme a obrigação da fase 5. Para testar a transferência mesmo quando outro projeto executa rustup.exe, a amostra passou de um download parcial a uma pasta Program Files criada dentro de projeto descartável. A amostra anterior foi preservada corretamente quando o Rustup estava em uso. Com --timeout=1200000 o workflow:next executou as 5 verificações em modo estrito e aprovou 5/5, incluindo os 4 fluxos focados. SHA256 do último executável 5170006F6025478A06895F5F4620DC82E9E70C7F59572EF95AF9583EDE7A61EA. Medição aos 60 s na repetição final +1604780032 bytes, controle +174309376. Evidências atualizadas em runtime/phase-5 e last-check-output.json. A etapa formal aguarda validação independente do contrato. O comando harness:validate gerou validator-prompt.txt e o estado waiting_validation. O plano de verificação mantém o especialista desativado, sem agent-execution que o habilite.
