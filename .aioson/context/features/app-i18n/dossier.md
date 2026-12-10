---
feature_slug: app-i18n
schema_version: "1.2"
created_by: dossier-init
created_at: 2026-12-10T02:40:20.516Z
status: active
classification: MEDIUM
last_updated_by: dossier-init
last_updated_at: 2026-12-10T02:40:20.516Z
bootstrap_hash: 4898a8bf9cb4
---
## Why

Hoje todo texto que o Aioson OS Monitor mostra está escrito em português direto no código das telas e do backend Rust, e o README público avisa que "The UI is in Brazilian Portuguese". Esta feature faz o app falar português ou inglês, com o idioma vindo do Windows na primeira abertura e trocável em Configurações, e guarda todos os textos em um arquivo por idioma (`pt-BR.json`, `en.json`). Acrescentar outro idioma no futuro passa a ser copiar um desses arquivos, traduzir e gerar o app de novo, sem mexer em código.

## What

_(não encontrado — preencher manualmente)_

## Code Map

```yaml
files: []
modules: []
patterns: []
```

## Rules & Design-Docs aplicáveis

_(populado via dossier:link-rule)_

## Agent Trail

- **2026-12-10T02:40:20.516Z** | @product | _prd_

<!-- sha256:d653a74b7b6b32b8c5a380bd0fd5454bf5dc9b608980d4c852085ddca1e488d9 -->
**2026-12-10T02:40:20.530Z** | @product | _Agent Trail_

PRD: .aioson/context/prd-app-i18n.md; selected outcome: pt-BR + en from one JSON file per language shared by UI and Rust, Windows language on first launch + Idioma control in Settings applied live (user decision 2026-12-09); deferred: runtime-loaded language files, follow-Windows after manual choice, installer language, more languages; required CAPs: catalog, choice, backend-text, ai, format

<!-- sha256:28c0d9ac4d6d983d7c956a581f1c331250d42b4476cdd34592a5d7d8e870568b -->
**2026-12-10T02:47:39.104Z** | @sheldon | _Agent Trail_

PRD enriched in place after independent read-only repo review; value delta: text-dependent logic made language-proof (RULE-07, AC-17), scan rule catalog + window titles + elevated errors + settings validation in scope, stored sentences vs structured records clarified, Windows display language read by backend, file tag = formatting locale (en = en-US 12h), primary-language matching for added languages, numeric inputs per language; opportunity disposition: none beyond scope; prototype: none; remaining risk: notification action re-registration on switch (Planner early proof)

<!-- sha256:4c141874b7f8057296e0c76b494bca170b754b6882c0afc64383fd2c9f592e4d -->
**2026-12-10T03:17:05.419Z** | @planner | _Code Map_

Plan: .aioson/context/implementation-plan-app-i18n.md; production entry: release binary via tests/e2e/release-app.ts; vertical phases: 1 language choice+catalog+settings+tray, 2 formats, 3 language-proof logic codes, 4 disk/cleanup screens+scan catalog+AI review, 5 pressure/docker/alert/tray popover+advisor, 6 English e2e sweep+README; execution: single dev, one feature (owner choice 2026-12-10)

## Revision Requests

_(vazio)_
