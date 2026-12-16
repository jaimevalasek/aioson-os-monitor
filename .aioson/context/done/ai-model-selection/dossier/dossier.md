---
feature_slug: ai-model-selection
schema_version: "1.2"
created_by: dossier-init
created_at: 2026-12-12T06:35:32.787Z
status: active
classification: SMALL
last_updated_by: dossier-init
last_updated_at: 2026-12-12T06:35:32.787Z
---
## Why

(lightweight workflow context cache)

## What

(populated as evidence becomes available)

## Code Map

```yaml
files: []
modules: []
patterns: []
```

## Rules & Design-Docs aplicáveis

_(vazio — populado a partir da Phase 2)_

## Agent Trail

_(vazio — populado a partir da Phase 2)_

_(10 older Agent Trail entries, 2026-12-12 to 2026-12-12, are in [dossier-trail-archive.md](dossier-trail-archive.md); phases they name: 1, 2, 3. Read it for an earlier phase's evidence, verdict or decision.)_

<!-- sha256:118b9eccc7196abaf4a6e14a86b54757813ca03122d11e4c114b04396f8e88e1 -->
**2026-12-12T08:29:46.114Z** | @dev | _Agent Trail_

Phase 3 preflight. CAP-MS-reserve AC-MS-10 a AC-MS-13 e CAP-MS-use AC-MS-14 a AC-MS-16. Caminhos de escrita previstos src/lib/pressure-advisor.test.ts, src-tauri/src/ai/mod.rs, src-tauri/src/ai/provider.rs, src-tauri/src/ai/service.rs, src-tauri/src/pressure/advisor.rs, src-tauri/src/pressure/service.rs, src/lib/review.ts, src/lib/pressure-advisor.ts, src/lib/review.test.ts, src-tauri/tests/ai_review.rs, src-tauri/tests/pressure_advisor.rs, locales/pt-BR.json, locales/en.json, tests/e2e/ai-model-selection.spec.ts, src/routes/settings/settings-page.test.ts, src/routes/settings/pressure/pressure-settings-page.test.ts e contrato de validação da feature. Reutilizar a linha da escada, o estado da revisão e os motivos seguros. Verificar com cargo test em ai_review, ai_catalog, pressure_advisor, settings_store, npm test de revisão, conselheira e configurações, npm run check e harness:check no release isolado com WebView2. Confirmar resposta direta, troca, regras locais, novo par na repetição, prazo, cancelamento e nenhuma saída bruta. Se indisponível, seguir só com regras e permitir repetição. Sem pressão provocada ou envio de dados pessoais.

<!-- sha256:0701fdaedbcba37b452405e5c8485db73ce65bd4375c7666bfc09435d41bfac8 -->
**2026-12-12T09:21:17.473Z** | @dev | _Agent Trail_

Etapa 3, ajuste técnico de AC-MS-14 e AC-MS-17. O layout compartilhado oculta .scan-meta abaixo de 860 px e a janela Tauri permite largura de 720 px. Manter o mesmo elemento da revisão em src/routes/review/+page.svelte com estilo local para preservar a origem e o motivo na janela mínima, sem alterar o cabeçalho geral ou os outros metadados. Confirmar no teste do release.

<!-- sha256:3fbdf155f8cc4b3cf251846423c3c4ff3d604ccdb701b9e47f8ec48cb02b9e84 -->
**2026-12-12T09:37:52.020Z** | @dev | _Agent Trail_

Etapa 3 concluída com um único DEV. CAP-MS-reserve AC-MS-10 a AC-MS-13 e CAP-MS-use AC-MS-14 a AC-MS-16. src-tauri/src/ai/{selection,mod,provider,service}.rs, src-tauri/src/pressure/{advisor,service}.rs, src/lib/{review,pressure-advisor}.ts, src/routes/review/+page.svelte e locales/{pt-BR,en}.json. A revisão e a conselheira identificam quem respondeu, explicam a troca ou o uso de regras e preservam o resumo. Falhas, inclusive limites de uso, passam por categorias traduzidas, sem saída bruta. A revisão sem itens não atribui resposta a uma CLI. Repetir captura a seleção atual, o cancelamento impede nova tentativa e a publicação do sinal da conselheira respeita desligamento concorrente. Ajuste local de visibilidade no cabeçalho da revisão a 720 px, sem alterar o cabeçalho geral. Testes em src-tauri/tests/{ai_review,pressure_advisor}.rs, src/lib/{review,pressure-advisor}.test.ts e tests/e2e/ai-model-selection.spec.ts. Verificação final em .aioson/plans/ai-model-selection/last-check-output.json. aioson harness:check --slug=ai-model-selection passou 5/5, release otimizado --no-bundle com identificador isolado com.cleandev.app.catalogcheck e WebView2 sem fechar a instalação. Cinco cenários reais passaram, nenhum pulado. Catálogos das CLIs instaladas com 13 opções de Claude e 12 de Codex, edição, gravação e reinício. No disco sem CLIs, Analisar agora mostrou o motivo de só regras, trocar para padrão e salvar não chamou a IA, Tentar de novo registrou Codex e depois Claude Code. Visibilidade confirmada no mínimo de 720 px. Na Saúde sem CLIs com alvo vazio e limite ajustado na instância isolada, uma consulta após 30 s no mesmo episódio mostrou falta do Codex e reserva sem modelo. Sem criar carga nem agir em processos do dono. Sem trânsito de dados reais nesses cenários. O teste usa perfil WebView2 separado da pasta sintética e calibra o limite de teste pela própria leitura na faixa de histerese, sem afetar o Monitor instalado. npm run check sem erros ou avisos, npm test -- --maxWorkers=2 passou 317/317, 80 testes nativos automáticos passaram no recorte. Dois testes opt-in adicionais com dados apenas sintéticos foram executados de verdade, separados da janela e sem executor de ações. selected_model_live_disk_review passou com gpt-6-luna high. Haiku 5.5 low retornou limite semanal, sem sucesso direto nesta conta. Após tratar essa condição, selected_model_live_pressure_sequence confirmou que o Monitor identificou o limite de uso e recebeu resposta válida de gpt-6-luna high como reserva. Zero chamadas de ferramentas nos dois fluxos. Não repetir o teste histórico de inferência com modelos padrão. ac:test-audit --strict PASS nos 17 critérios, incluindo verificações executadas explicitamente sob as guardas de ambiente. rules:check --changed sem HIGH, apenas tamanho preexistente de run em lib.rs. git diff --check limpo. verification:plan ao fim da feature indica QA independente. Sem publicação, instalação ou commit.

<!-- sha256:1bde9a41811b60673e9dd6f92d037606a615e8c5b78dc0a45afa3792d7b70d71 -->
**2026-12-12T10:03:54.877Z** | @dev | _Agent Trail_

Validação contratual exigida pelo CLI para completar DEV. Com o timeout padrão de 300000 ms o build otimizado ultrapassou o limite. Com --timeout=2400000 o harness passou 5/5 e os cinco cenários WebView2 foram executados. O validador do contrato em contexto isolado também aprovou os cinco critérios e harness:apply-validation registrou ready_for_done_gate=true. Trata-se de validação mecânica do contrato, anterior à QA independente da feature. Ao terminar a QA, passar --timeout=2400000 a workflow:next e harness:check para comportar o release Rust com LTO. O teste real de pressão usa apenas a instância de teste, observa o relógio do app e não gera carga.

<!-- sha256:f33f9903c9333a92d07ce642e8d030a2950dd392b71d03516f9aa4a11503f622 -->
**2026-12-12T10:11:52.156Z** | @dev | _Agent Trail_

Phase 3 closed; next: QA. Decisions not on disk: O dono pediu um único DEV até QA automática. DEV concluído, workflow:next já confirmou QA e o validador independente aprovou o contrato 5/5. Usar --timeout=2400000 tanto em harness:check como workflow:next porque o build de release com LTO excede o limite padrão de 300 s. Manter identificador de teste com.cleandev.app.catalogcheck e spec tests/e2e/ai-model-selection.spec.ts com --output=test-results/ai-model-selection e porta CDP livre. Não fechar o Monitor instalado, executar limpezas ou gerar pressão na máquina. Apenas inferência autorizada com dados sintéticos e Codex gpt-6-luna ou Claude Code Haiku 5.5, sem repetir o teste legado com modelos padrão. Haiku 5.5 indicou limite semanal. Codex respondeu como reserva no teste sintético de pressão. Ver evidências no dossiê e OBS-8eab45 sobre o cabeçalho compartilhado. Sem publicação ou commit.

<!-- sha256:4c118d0c2386c7c4239ec0b0d68d4609c0e2e0ec42f2533fc6dcc3d089568a4f -->
**2026-12-12T10:21:03.314Z** | @qa | _Agent Trail_

QA independente FAIL. AC-MS-10 em CAP-MS-reserve. No release isolado, com Codex gpt-6-luna high e reserva salva fora do catálogo, a ajuda promete tentar Claude Code. A prévia e o IPC de pressão confirmam Codex e só regras. Reproduzido duas vezes. node .aioson/context/features/ai-model-selection/qa-evidence/missing-backup.mjs falha com código 1. Ver qa-report-ai-model-selection.md e a captura backup-missing.png. Outros 16 critérios passaram, incluindo recuperação de gravação e reinício. Passaram 80 Rust, 117 Vitest, 5 WebView2 e 2 testes adicionais com dados sintéticos e CLIs reais, incluindo limite do Claude Code e resposta da reserva Codex. Sem limpeza ou carga induzida. Corrigir a ajuda conforme o bloqueio nativo e voltar à QA.

<!-- sha256:00900797916dc32b224d8032858d4a3ff0a80dd899ff2c74d110c33f18873a28 -->
**2026-12-12T16:01:04.208Z** | @dev | _Agent Trail_

Phase 3 preflight: correção única de CAP-MS-reserve AC-MS-10 nas etapas 2 e 3. Caminhos conferidos no plano e na árvore, sem divergência. Escrever somente src/lib/components/AiPreferences.svelte, locales/pt-BR.json, locales/en.json e src/routes/settings/settings-page.test.ts. O release reproduziu o erro em node .aioson/context/features/ai-model-selection/qa-evidence/missing-backup.mjs, saída 1. Exercitar os dois idiomas, inversão de provedor, ausência e retorno de modelo ou esforço, falha de atualização e preservação dos valores. npm test -- src/routes/settings/settings-page.test.ts e npm run check. Recompilar e rodar harness:check com identificador isolado e repetir a reprodução na janela Configurações → Revisão por IA. Manter a política de execução nativa e a instalação em uso.

<!-- sha256:9f4e9c55918c5397e00d9d1b58ce8eb352a212b7f0f6e214024a728e314c83a7 -->
**2026-12-12T16:11:27.818Z** | @dev | _Agent Trail_

Correção de QA 1/1 concluída pelo Dev em CAP-MS-reserve AC-MS-10. Em src/lib/components/AiPreferences.svelte a ajuda usa o bloqueio da reserva devolvido pelo mesmo get_ai_calls da prévia. A ausência de versão ou esforço não dá mais a entender que a CLI escolherá o nível. Textos em locales/pt-BR.json e locales/en.json. src/routes/settings/settings-page.test.ts verifica as duas ordens, retirada de modelo ou esforço, timeout, recuperação e preservação dos pares. Antes, npm test -- src/routes/settings/settings-page.test.ts -t AC-MS-10 --maxWorkers=1 saiu 1, 2 failed. Depois npm test -- src/routes/settings/settings-page.test.ts --maxWorkers=1 saiu 0, 19 passed. npm test -- src/lib/i18n.test.ts --maxWorkers=1 saiu 0, 8 passed. npm run check saiu 0, 0 errors and 0 warnings. aioson harness:check . --slug=ai-model-selection --timeout=2400000 --strict saiu 0, Checks 5/5 passed. 71 Vitest, 80 Rust, 5 cenários WebView2 sem saltos. node .aioson/context/features/ai-model-selection/qa-evidence/missing-backup.mjs passou de saída 1 para saída 0, Codex, depois só regras. Release Tauri isolado com perfis separados. Conferência extra em Configurações no WebView2, com Haiku 4.5 sem níveis e versão ausente de Codex, pt-BR a 1440 e inglês a 720, ambos os temas. Descrição acessível igual à ajuda, sem cortes, duas fontes locais carregadas. Troca dos provedores, desligar e ligar e correção manual restauraram a ordem elegível sem alterar o par salvo. Imagens test-results/ai-model-selection-fix. A medição estática global confunde confirm local com diálogo e fontes empacotadas com ausentes. Identidade técnica e estilos mantidos. rules:check --changed sem HIGH, um MED prévio no tamanho de run. ac:test-audit --strict 17/17. Sem mudança na seleção Rust, nova inferência, carga induzida, limpeza, instalação ou commit. Solicita QA final independente.

<!-- sha256:d79252cde99de12ddc9889cc09e00acb6191a72e27c32ebb3e688dd3bd020526 -->
**2026-12-12T16:19:30.548Z** | @dev | _Agent Trail_

O comando aioson workflow:next . --expect-feature=ai-model-selection --complete=dev --tool=codex --timeout=2400000 --json saiu 0 e devolveu a etapa à QA. A verificação automática refez o build e aprovou os cinco critérios. Na segunda execução WebView2, quatro cenários passaram e a guarda de RAM abaixo de 53% pulou o cenário de pressão já aprovado na primeira execução. RAM observada 52,46%, sem carga induzida. No último binário, SHA-256 d5b8584493e1166695cf336d742ece965f584d679bc476058baa2890e824bff6, nova execução de node .aioson/context/features/ai-model-selection/qa-evidence/missing-backup.mjs saiu 0 e confirmou a ajuda sobre as regras locais. O relatório original fica para revalidação independente.

<!-- sha256:5a0db319852b6cc0ec72b53ddd64f05ded4dc8ea448a79ead8a4825985b0e787 -->
**2026-12-12T16:19:39.874Z** | @dev | _Agent Trail_

Phase 3 closed; next: QA. Decisions not on disk: Correção única de reserva indisponível entregue ao fluxo, que retornou à QA final. Use o script da reprodução original e verifique a ajuda nos dois idiomas. A pressão passou na primeira rodada, a segunda a pulou por RAM abaixo de 53%. Não produzir carga nem fechar a instalação. Para o workflow, usar --timeout=2400000 no build de release isolado.

<!-- sha256:73d8118a5bae74c58d914b5194829dc4d1aefa7a8965a325e5b3d4029c96f8f8 -->
**2026-12-13T00:33:11.767Z** | @qa | _Agent Trail_

QA final PASS nos 17 critérios. No WebView2 isolado, missing-backup.mjs voltou com código 0. backup-help.mjs conferiu modelo e esforço indisponíveis, duas ordens e idiomas, descrição acessível e recuperação após salvar na tela de pressão. Testes focados passaram em 80 Rust e 127 Vitest. A conselheira ficou ociosa na primeira execução, depois passou em episódio crítico observado via IPC aos 31 e 33 segundos, sem gerar carga. Evidências em qa-report-ai-model-selection.md e qa-evidence. Sem nova inferência ou alteração da instalação.

<!-- sha256:a8239f732c6284498073ae3e553eb5b521c45ca69a9a95fa3c5baa26a9465f21 -->
**2026-12-13T00:44:11.790Z** | @qa | _Agent Trail_

Gate D aprovado, fluxo de QA encerrado, sem etapa pendente. O contrato final passou em 5/5, registrado em .aioson/plans/ai-model-selection/last-check-output.json. No último WebView2, 4 cenários passaram e 1 foi pulado pela guarda de RAM abaixo de 53%. O cenário de pressão passou na execução independente com o mesmo código, conforme qa-evidence/episode.json. Após recompilar, SHA-256 f10cf1095b9d36f86e2764074c0dd1aa6ba8dc67a83790e84cfd79112b12ae66. missing-backup.mjs e backup-help.mjs passaram novamente neste binário, nas duas ordens e idiomas. Aviso de escopo só nos 2 caminhos anteriores à funcionalidade citados no relatório. Arquivamento manual pendente.

## Revision Requests

_(vazio — populado a partir da Phase 2)_
