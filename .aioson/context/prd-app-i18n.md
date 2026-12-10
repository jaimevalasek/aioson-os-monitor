---
feature: app-i18n
classification: MEDIUM
feature_completeness: required
product_scope: approved
prd_ready: approved
sheldon_review: approved
prototype: null
prototype_status: none
prototype_feature: null
identity: .aioson/context/identity.md
identity_status: project
---

# PRD: Idiomas da interface — português e inglês (Aioson OS Monitor)

## Vision

Hoje todo texto que o Aioson OS Monitor mostra está escrito em português direto no código das telas e do backend Rust, e o README público avisa que "The UI is in Brazilian Portuguese". Esta feature faz o app falar português ou inglês, com o idioma vindo do Windows na primeira abertura e trocável em Configurações, e guarda todos os textos em um arquivo por idioma (`pt-BR.json`, `en.json`). Acrescentar outro idioma no futuro passa a ser copiar um desses arquivos, traduzir e gerar o app de novo, sem mexer em código.

## Problem and users

- **Ator principal:** o dono (desenvolvedor solo, Windows 11 em português), que quer ver o app em inglês quando quiser e preparar o terreno para outros idiomas.
- **Ator secundário:** quem baixa o projeto do GitHub (README em inglês, licença MIT) com o Windows em outro idioma. Hoje abre um app inteiro em português.
- **Situação que dispara:** pedido do dono em 2026-12-09: "Daria para implementar o i18n para colocar em inglês e português… um arquivo pt-br.json, en.json… para adicionar outras linguagens é só duplicar e traduzir".
- **Contorno atual:** nenhum; o texto está fixo no código (≈ 490 linhas com texto em 39 componentes Svelte e 18 módulos TS; ≈ 480 textos em Rust: bandeja, notificações, mensagens de erro, motivos das marcas, avisos às sessões, instruções da IA). Datas e números também estão fixos em pt-BR (`Intl.NumberFormat('pt-BR')`, `toLocaleDateString('pt-BR')`, `replace('.', ',')` na dica da bandeja).
- **Custo de não fazer:** o app continua inutilizável para quem não lê português, e cada idioma futuro exigiria caçar textos no código.

## Feature Capability Map

| CAP | Promised outcome | Actor / trigger | Scope decision | Rationale |
|---|---|---|---|---|
| CAP-app-i18n-catalog | Todo texto de interface sai de um arquivo por idioma (`pt-BR.json`, `en.json`), um só conjunto usado pelas telas e pelo backend; os dois idiomas saem completos; um idioma novo entra copiando, traduzindo e gerando o app, sem mudar código | dono / mantenedor ao gerar o app | required | pedido explícito do dono: "é só duplicar e traduzir" |
| CAP-app-i18n-choice | Na primeira abertura o idioma segue o Windows (português → pt-BR; qualquer outro → inglês); em Configurações o usuário escolhe o idioma e a troca vale na hora em todas as janelas e na bandeja, e fica gravada | usuário ao abrir o app / em Configurações | required | decisão do usuário (2026-12-09): "Segue o Windows + opção" |
| CAP-app-i18n-backend-text | Texto gerado pelo backend segue o idioma escolhido: dica e menu da bandeja, títulos das janelas, notificações do Windows (título, corpo, botões), mensagens de erro e recusa mostradas nas telas (inclusive as do processo com permissão de administrador e as da validação de Configurações), motivos das marcas (órfão, esquecido, duplicado) e a origem da árvore, textos da escada e da emergência, avisos às sessões dos agentes, e o catálogo de regras da varredura (rótulo da fonte, explicação, custo de regenerar e ação de cada regra); nenhuma decisão do app depende do texto traduzido | usuário vendo qualquer superfície | required | sem isso o app fica metade em cada idioma |
| CAP-app-i18n-ai | Explicações geradas pela IA (revisão da limpeza: explicação e custo de regenerar; conselheira de pressão) são pedidas no idioma escolhido, inclusive num idioma acrescentado depois | usuário lendo uma explicação nova | required | hoje as instruções pedem "em português do Brasil" fixo |
| CAP-app-i18n-format | Números, datas e horas seguem as convenções do idioma (pt-BR: `3,9 GB`, `09/12/2026`, `14:05`; inglês, convenção en-US: `3.9 GB`, `12/09/2026`, `2:05 PM`), inclusive nos campos numéricos de Configurações | usuário lendo tamanhos e horários | required | `3,9 GB` numa tela em inglês parece erro |

## Source Coverage

Sem briefing nem `PROM-*` para esta feature. Fonte: pedido do dono no chat (2026-12-09) e decisão do usuário sobre a escolha do idioma (2026-12-09, opção "Segue o Windows + opção"). Ambos estão cobertos por CAP-app-i18n-catalog e CAP-app-i18n-choice.

## Current System Fit

| CAP | Existing behavior / evidence | Fit decision | Required product delta |
|---|---|---|---|
| CAP-app-i18n-catalog | Nenhuma estrutura de tradução: nenhum pacote de i18n em `package.json` nem em `src-tauri/Cargo.toml`; textos literais em `src/routes/**/+page.svelte`, `src/lib/components/*.svelte`, `src/lib/*.ts` (ex.: `src/lib/pressure.ts` `outsideLabel`, `treeWhy`) e em `src-tauri/src/**` (ex.: `src-tauri/src/monitor/tray.rs`, `src-tauri/src/monitor/notify.rs`, `src-tauri/src/pressure/trees.rs`). O ponto mais próximo, `src/lib/format.ts`, só formata valores e não guarda textos | new | Criar o conjunto de arquivos por idioma (um por idioma, mesmas chaves) e tirar os textos fixos do código das telas e do backend; preservar a voz atual do produto em `pt-BR.json` palavra por palavra |
| CAP-app-i18n-choice | `src-tauri/src/settings/store.rs` grava `Settings { theme, … }`; `src/routes/settings/+page.svelte` tem o controle "Tema" (Tinta / Porcelana) que grava na hora via `set_theme` e se aplica sem reiniciar | extend | Acrescentar "Idioma" ao lado do Tema, com o mesmo comportamento de gravar e aplicar na hora; um arquivo de configurações antigo, sem idioma, segue o Windows |
| CAP-app-i18n-backend-text | `src-tauri/src/monitor/tray.rs` monta a dica ("C: {n} GB livres · saudável") e o menu ("Abrir o Aioson OS Monitor", "Sair…"); `src-tauri/src/monitor/notify.rs` monta título, corpo e botões ("Revisar", "Depois") e `src-tauri/src/pressure/alerts.rs` os da pressão ("Desfazer", "Ver detalhes"), com os botões registrados uma vez na abertura; `src-tauri/tauri.conf.json` dá títulos às janelas ("· bandeja", "· emergência"); erros voltam como `String` em português (ex.: `src-tauri/src/docker/service.rs` "Não foi possível abrir o Docker Desktop…"); `src-tauri/src/pressure/trees.rs` grava motivos ("duplicado: o mesmo comando roda…"); `src-tauri/src/pressure/notice.rs` grava avisos às sessões em `session-notices.jsonl` para entrega em até 30 min; `src-tauri/src/scan/catalog.rs` (`RuleInfo`: `source_label`, `explanation`, `regen_cost`, `action`) e `src-tauri/src/scan/catalog_extended.rs` guardam ≈ 270 textos das regras; `src-tauri/src/elevated.rs` devolve erros em português do processo elevado; `src-tauri/src/settings/validate.rs` dá exemplos "ex.: 15 ou 12,5". Decisões dependem do texto português: `src/lib/away.ts` (`reason.startsWith('órfão'…)`), `src/lib/pressure-ladder.ts`, `src/routes/alert/+page.svelte` e `src-tauri/src/pressure/alerts.rs` (`origin.includes('sessão')`), `src-tauri/src/docker/service.rs` (`err.contains("passou de")`) | extend | Os mesmos textos passam a sair do arquivo do idioma escolhido; a bandeja, o menu e os títulos das janelas se atualizam na troca; as decisões que hoje leem texto passam a ler um código que não muda com o idioma (RULE-app-i18n-07) |
| CAP-app-i18n-ai | `src-tauri/src/ai/payload.rs` pede "explanation" e "regenCost" "em português do Brasil" e envia os textos das regras do catálogo; `src-tauri/src/pressure/advice.rs` pede "diz em português…" | extend | Pedir as explicações no idioma escolhido no momento da chamada; as instruções à IA continuam internas (não vão para os arquivos de idioma), só o idioma de saída muda |
| CAP-app-i18n-format | `src/lib/format.ts` usa `Intl.NumberFormat('pt-BR')` e `toLocaleTimeString('pt-BR')`; `src/lib/away.ts`, `src/lib/quarantine.ts`, `src/lib/components/PressureRuler.svelte`, `src/routes/+page.svelte` e `src/routes/docker/+page.svelte` fixam `'pt-BR'`; `src/app.html` declara `lang="pt-BR"`; `src-tauri/src/monitor/tray.rs`, `src-tauri/src/monitor/notify.rs`, `src-tauri/src/pressure/alerts.rs` e `src-tauri/src/quarantine/mod.rs` trocam `.` por `,`; `src-tauri/src/pressure/notice.rs` usa relógio de 24 h; `src/lib/settings-validation.ts` converte `.` digitado em `,` | extend | Formatar e aceitar números com as convenções do idioma escolhido; o documento declara o idioma em uso |

## MVP scope

- Dois idiomas completos: português do Brasil (texto atual, sem reescrever a voz) e inglês.
- Um arquivo por idioma numa única pasta do projeto, usado pelas telas e pelo backend. Cada arquivo declara o nome do idioma na própria língua ("Português (Brasil)", "English"), que é como ele aparece em Configurações.
- Idioma inicial vindo do idioma de exibição do Windows; controle "Idioma" em Configurações, gravado e aplicado na hora.
- O nome de cada arquivo é a etiqueta do idioma (`pt-BR`, `en`, `es`…) e também define as convenções de número, data e hora; `en` segue a convenção en-US (relógio de 12 h com AM/PM).
- As chaves dos textos são identificadores técnicos em inglês (ex.: `tray.menu.open`); os valores são o texto do produto: `pt-BR.json` no idioma do projeto e `en.json` como texto de produto em inglês, por intenção.
- Cada texto pode ter forma de singular e de plural.
- Cobertura: todas as telas e janelas (principal, bandeja/popover, alerta, relatório da ausência), dica e menu da bandeja, notificações, mensagens vindas do backend, avisos às sessões dos agentes, explicações da IA, números e datas.
- Verificação automática que impede gerar o app com um arquivo de idioma incompleto ou com variáveis trocadas.
- README: dizer que a interface existe em português e inglês e como acrescentar um idioma.

## Out of scope

- Idiomas além de pt-BR e inglês nesta entrega (o caminho para acrescentar faz parte; a tradução não).
- Carregar arquivos de idioma sem gerar o app de novo (por exemplo, uma pasta de idiomas do usuário) — adiado.
- Uma opção "seguir o Windows" depois de uma escolha manual — adiado; antes da primeira escolha, o app segue o Windows a cada abertura.
- Idioma do instalador (MSI/NSIS) — adiado.
- Idiomas da direita para a esquerda e plurais complexos além de singular/plural — adiado.
- Traduzir o que não é do app: nomes de processos, caminhos, comandos, nomes de projetos e texto de erro que o próprio Windows devolve.
- Reescrever texto já gravado (histórico, gravador de voo, relatório da ausência, explicações antigas da IA).
- Comentários de código, logs técnicos e artefatos do AIOSON.

## User flows

1. **Primeira abertura, Windows em inglês:** o app abre em inglês em todas as janelas; a dica da bandeja diz, por exemplo, "Aioson OS Monitor · C: 40.1 GB free · healthy".
2. **Primeira abertura, Windows em português:** o app abre como hoje, palavra por palavra.
3. **Trocar em Configurações:** o usuário abre Configurações, vê "Idioma" com "Português (Brasil)" e "English", escolhe o outro. Sucesso: a tela de Configurações, as demais janelas abertas, a dica e o menu da bandeja mudam na hora, sem reiniciar; reabrindo o app, o idioma escolhido continua. Falha ao gravar: a escolha volta para a anterior e aparece um aviso de erro no idioma em uso, como já acontece com o Tema.
4. **Depois da troca:** a próxima notificação, a próxima mensagem de erro e a próxima explicação da IA saem no novo idioma; o histórico já gravado continua legível como foi gravado.
5. **Mantenedor acrescenta um idioma:** copia `en.json` para, por exemplo, `es.json`, traduz os valores, troca o nome do idioma e gera o app. Sucesso: "Español" aparece em Configurações. Falha: se faltar uma chave ou uma variável (`{gb}`) estiver errada, a verificação automática aponta o arquivo e a chave e impede gerar o app.

## Success metrics

- Com o idioma em inglês, uma passada pelas telas, janelas, bandeja e notificações não encontra texto do app em português (medido na revisão do QA, uma vez, antes de fechar).
- Acrescentar um idioma de teste não exige nenhuma mudança fora do novo arquivo (medido por um teste com um arquivo de idioma extra).
- Em português, a interface continua idêntica à de hoje: os testes atuais de texto em português continuam passando sem mudar o texto esperado; a preparação dos testes pode fixar o idioma pt-BR (o ambiente de teste e a máquina de quem roda os testes não decidem o idioma).

## Prototype contract

- status: none
- prototype: none
- manifest: none
- excluded historical references: `.aioson/briefings/c-drive-space-guard/` → c-drive-space-guard (in_progress); não governa esta feature.
- A única superfície nova é o controle "Idioma" em Configurações, que repete o padrão visual do controle "Tema" existente em `src/routes/settings/+page.svelte`. O resto do app mantém o layout de hoje; só o texto muda.
- identity: .aioson/context/identity.md

## Visual identity

`identity: .aioson/context/identity.md` (projeto). Restringe o controle novo às mesmas vozes e materiais do controle Tema (estrutura em sans, valores de máquina em mono). Textos em inglês costumam ter outro tamanho: nenhuma tela pode cortar ou sobrepor texto em nenhum dos dois idiomas.

## Business Rules

| Rule | Statement | Kind | Applies to | Source |
|---|---|---|---|---|
| RULE-app-i18n-01 | O idioma em uso é a escolha gravada em Configurações. Sem escolha gravada (ou com uma escolha que não existe mais entre os arquivos), vale o idioma de exibição do Windows, lido pelo backend (nunca o formato regional nem o idioma do navegador interno): primeiro um arquivo com a etiqueta exata (`pt-BR`), depois um com o mesmo idioma principal (`pt-PT` → `pt-BR`; `es-MX` → `es`), senão inglês; idioma do Windows ilegível → inglês. Com os dois arquivos desta entrega, português → pt-BR e qualquer outro → inglês | rule | CAP-app-i18n-choice | decisão do usuário 2026-12-09; correspondência por idioma principal para cumprir "acrescentar idioma sem mexer em código" |
| RULE-app-i18n-02 | `pt-BR.json` é a referência: todo arquivo de idioma entregue tem exatamente as mesmas chaves e, em cada texto, as mesmas variáveis; o campo do nome do idioma é obrigatório e só ele muda de valor por definição | invariant | CAP-app-i18n-catalog | pedido do dono ("só duplicar e traduzir") |
| RULE-app-i18n-03 | Se faltar um texto no idioma em uso, aparece o texto em inglês; nunca aparece uma chave crua nem um espaço vazio. Como a verificação automática barra arquivos incompletos, esse caminho só acontece com um arquivo mal formado ou em teste; um arquivo de idioma ilegível (JSON inválido) não derruba o app: ele some da lista e vale RULE-app-i18n-01 | rule | CAP-app-i18n-catalog | qualidade mínima de interface |
| RULE-app-i18n-04 | Nunca se traduz: o nome "Aioson OS Monitor", nomes de ferramentas e de processos (Cargo, Docker, npm), caminhos, comandos, nomes de projetos, unidades (GB, MB, %) e texto de erro devolvido pelo Windows; descrições em volta deles ("target do Cargo" → "Cargo target", "Temp do usuário" → "User temp") são traduzidas | rule | feature-wide | evidência: esses valores identificam coisas reais da máquina |
| RULE-app-i18n-05 | Registros guardados como dados (tipo do evento, alvo, números) aparecem no idioma em uso; frases guardadas como texto (motivos de auditoria, notas da quarentena, motivos de itens do lote, explicações da IA, avisos às sessões ainda não entregues) continuam no idioma em que foram escritas; notificações já exibidas no Windows ficam como estão | invariant | CAP-app-i18n-backend-text, CAP-app-i18n-ai | registros são evidência do que aconteceu |
| RULE-app-i18n-06 | A troca de idioma não reinicia o app nem interrompe nada em andamento (varredura, lote, escada de alívio); só o controle "Idioma" grava o idioma: salvar outras configurações ou "Restaurar padrões" não o muda | invariant | CAP-app-i18n-choice | o app vigia a máquina o tempo todo |
| RULE-app-i18n-07 | Nenhuma decisão do app depende de texto traduzido: motivos (órfão, esquecido, duplicado), origem da árvore (sessão de agente) e erros que mudam o comportamento (tempo esgotado do Docker) viram um código estável mais parâmetros, e a frase é montada na hora de mostrar; registros antigos sem código continuam reconhecidos pelo texto português | invariant | CAP-app-i18n-backend-text | revisão independente: `away.ts`, `pressure-ladder.ts`, `alert/+page.svelte`, `alerts.rs`, `docker/service.rs` decidem por texto |
| RULE-app-i18n-08 | Um valor de idioma desconhecido ou de tipo errado no arquivo de configurações é ignorado sozinho; as outras configurações continuam valendo | invariant | CAP-app-i18n-choice | `src-tauri/src/settings/store.rs` lê o arquivo inteiro de uma vez |

## Decision Branches

| Branch | Condition | Expected behavior | AC |
|---|---|---|---|
| BR-app-i18n-01 | Sem escolha gravada e Windows em português (pt-BR, pt-PT…) | app em pt-BR | AC-app-i18n-01 |
| BR-app-i18n-02 | Sem escolha gravada e Windows em qualquer outro idioma | app em inglês | AC-app-i18n-02 |
| BR-app-i18n-03 | Escolha gravada que não existe mais entre os arquivos, ou arquivo de configurações antigo sem idioma | segue o Windows, sem erro | AC-app-i18n-12 |
| BR-app-i18n-04 | Falta um texto no arquivo do idioma em uso | mostra o texto em inglês | AC-app-i18n-11 |
| BR-app-i18n-05 | Gravar a escolha falha | volta para o idioma anterior e mostra o erro | AC-app-i18n-04 |
| BR-app-i18n-06 | Windows num idioma cujo idioma principal tem arquivo (ex.: `pt-PT`, ou `es-MX` com um `es.json`) | usa esse arquivo | AC-app-i18n-09 |
| BR-app-i18n-07 | Um arquivo de idioma é JSON inválido | o idioma some da lista; o app abre normalmente | AC-app-i18n-11 |

## Acceptance Criteria

| AC | CAP | Observable behavior | Evidence |
|---|---|---|---|
| AC-app-i18n-01 | CAP-app-i18n-choice | Sem escolha gravada e com o Windows em português, o app abre em pt-BR com os textos atuais, palavra por palavra (RULE-app-i18n-01) | teste automatizado da resolução do idioma + testes atuais de texto em português passando sem mudar o esperado |
| AC-app-i18n-02 | CAP-app-i18n-choice | Sem escolha gravada e com o Windows em inglês (ou espanhol, sem `es.json`), o app abre em inglês; com Windows `pt-PT`, em pt-BR; o idioma vem do Windows lido pelo backend, não do navegador interno (RULE-app-i18n-01) | teste automatizado da resolução do idioma |
| AC-app-i18n-03 | CAP-app-i18n-choice | Configurações mostra "Idioma" ("Language" em inglês) com um item por arquivo de idioma, cada um pelo próprio nome ("Português (Brasil)", "English"), e marca o idioma em uso | teste automatizado da tela de Configurações |
| AC-app-i18n-04 | CAP-app-i18n-choice | Escolher outro idioma muda na hora, sem reiniciar, a janela principal, o popover da bandeja, a janela de alerta, a dica, o menu e os títulos das janelas; ao reabrir o app o idioma continua; se gravar falhar, volta ao anterior e mostra o erro; salvar outras configurações ou "Restaurar padrões" não muda o idioma (RULE-app-i18n-06) | teste automatizado (troca, gravação, falha) + smoke no app real |
| AC-app-i18n-05 | CAP-app-i18n-backend-text | Depois da troca, as notificações do Windows (crítico do C:, limpeza automática, pressão) saem com título, corpo e botões no novo idioma, e os botões continuam funcionando; as já exibidas ficam como estão | teste automatizado do texto das notificações nos dois idiomas |
| AC-app-i18n-06 | CAP-app-i18n-backend-text | Mensagens geradas pelo backend e mostradas nas telas (erros, recusas, erros do processo de administrador, validação de Configurações, motivos órfão/esquecido/duplicado, origem da árvore, textos da escada e da emergência, avisos às sessões criados depois da troca, rótulo/explicação/custo/ação das regras da varredura) saem no idioma em uso; nomes de ferramentas ficam iguais | testes automatizados no backend nos dois idiomas |
| AC-app-i18n-07 | CAP-app-i18n-ai | Uma explicação pedida à IA depois da troca (revisão da limpeza: explicação e custo de regenerar; conselheira de pressão) é pedida no idioma em uso, nomeado pela etiqueta e pelo nome do arquivo, também para um idioma acrescentado depois | teste automatizado das instruções enviadas à IA nos dois idiomas |
| AC-app-i18n-08 | CAP-app-i18n-format | Em pt-BR os valores aparecem como `3,9 GB`, `09/12/2026` e `14:05`; em inglês como `3.9 GB`, `12/09/2026` e `2:05 PM`; vale nas telas, na dica da bandeja, nas notificações e nos avisos; campos numéricos de Configurações aceitam e mostram `12,5` em pt-BR e `12.5` em inglês, e os exemplos das mensagens de validação seguem o idioma | teste automatizado da formatação nos dois idiomas |
| AC-app-i18n-09 | CAP-app-i18n-catalog | Um arquivo de idioma a mais (ex.: de teste) aparece em Configurações pelo próprio nome e pode ser escolhido, sem nenhuma mudança de código além do arquivo | teste automatizado com um arquivo de idioma extra |
| AC-app-i18n-10 | CAP-app-i18n-catalog | A verificação automática falha, apontando arquivo e chave, quando um arquivo de idioma tem chave a menos, chave a mais ou variável diferente da referência `pt-BR.json` (RULE-app-i18n-02) | teste automatizado que roda junto com os testes do projeto |
| AC-app-i18n-11 | CAP-app-i18n-catalog | Com um texto faltando no idioma em uso, aparece o texto em inglês; nunca a chave crua nem vazio; um arquivo de idioma com JSON inválido some da lista sem derrubar o app (RULE-app-i18n-03) | teste automatizado |
| AC-app-i18n-12 | CAP-app-i18n-choice | Um arquivo de configurações de antes desta feature (sem idioma), com um idioma que não existe mais ou com um valor de tipo errado carrega sem erro e segue o Windows; as outras configurações continuam iguais (RULE-app-i18n-01, RULE-app-i18n-08) | teste automatizado de leitura das configurações |
| AC-app-i18n-13 | CAP-app-i18n-catalog | Com o idioma em inglês, nenhuma tela, janela, bandeja ou notificação mostra texto do app em português, e nenhum texto fica cortado ou sobreposto nos dois idiomas | e2e em inglês passando por todas as telas + revisão visual manual do QA |
| AC-app-i18n-14 | CAP-app-i18n-backend-text | Depois da troca, histórico, gravador de voo e relatório da ausência continuam abrindo: rótulos e estrutura aparecem no idioma em uso; frases guardadas como texto (motivos de auditoria, notas da quarentena, explicações antigas da IA) aparecem como foram escritas; o que for produzido depois sai no novo idioma (RULE-app-i18n-05) | teste automatizado com registros gravados antes da troca |
| AC-app-i18n-15 | CAP-app-i18n-catalog | Nomes de processos, caminhos, comandos, projetos, unidades e o nome "Aioson OS Monitor" aparecem iguais nos dois idiomas (RULE-app-i18n-04) | teste automatizado nos dois idiomas |
| AC-app-i18n-17 | CAP-app-i18n-backend-text | Em inglês, uma árvore marcada como órfã/esquecida/duplicada, uma árvore iniciada por sessão de agente e o tempo esgotado do Docker têm o mesmo comportamento que em pt-BR (rótulo "encerrado" certo no relatório, aviso à sessão no modal e no alerta, nota "sem resposta em 20 s"); registros antigos em português continuam reconhecidos (RULE-app-i18n-07) | testes automatizados da escada, do alerta, do relatório da ausência e do Docker rodando em inglês + registro antigo em português |
| AC-app-i18n-16 | CAP-app-i18n-catalog | O README diz que a interface existe em português e inglês e explica como acrescentar um idioma (copiar, traduzir, gerar) | inspeção manual do QA |

## Open questions

- (não bloqueante, Planner) Os botões das notificações são registrados uma vez na abertura (`src-tauri/src/monitor/notify.rs`, `src-tauri/src/pressure/alerts.rs`). O Planner deve provar cedo, numa fase curta, que dá para registrá-los de novo na troca de idioma sem perder os cliques; o comportamento exigido é o de AC-app-i18n-05.

- (não bloqueante, Planner) A feature `c-drive-space-guard` está em andamento com muitas mudanças ainda não commitadas em telas que esta feature também altera. O Planner deve definir a ordem (fechar/commitar aquela antes, ou isolar) para não misturar as duas entregas.
- (não bloqueante, Planner) Onde fica a pasta única dos arquivos de idioma e como telas e backend a leem é decisão técnica do plano, desde que os arquivos sejam os mesmos para os dois lados.
