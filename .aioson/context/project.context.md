---
project_name: "Aioson OS Monitor"
project_type: "desktop_app"
profile: "developer"
framework: "Tauri 2"
framework_installed: false
classification: "SMALL"
interaction_language: "pt-BR"
conversation_language: "pt-BR"
design_skill: "interface-design"
test_runner: "cargo test"
auto_handoff: true
web3_enabled: false
web3_networks: ""
contract_framework: ""
wallet_provider: ""
indexer: ""
rpc_provider: ""
aioson_version: "1.88.2"
generated_at: "2026-12-03T20:19:40.000Z"
---

# Project Context

## Stack
- Backend: Rust (Tauri 2 core — leitura de disco, agendamento de verificações, execução das limpezas)
- Frontend: Svelte + TypeScript (Vite) dentro do WebView2
- Database: nenhum por enquanto (configuração local em arquivo; histórico a definir no @product)
- Auth: nenhum (app pessoal, usuário único)
- UI/UX: interface-design; app de bandeja (tray) + janela de dashboard/configurações

## Services
- Queues: [not applicable]
- Storage: [not applicable]
- WebSockets: [not applicable]
- Email: [not applicable]
- Payments: [not applicable]
- Cache: [not applicable]
- Search: [not applicable]

## Web3
- Enabled: no
- Networks: [not applicable]
- Contract framework: [not applicable]
- Wallet provider: [not applicable]
- Indexer: [not applicable]
- RPC provider: [not applicable]

## Installation commands
Toolchain já presente na máquina do dono (verificado em 2026-12-03): rustc/cargo 1.95.0, Node 24.19.0. WebView2 é nativo no Windows 11.

```bash
# Scaffold (executado pelo @dev como primeira fase do plano, não no setup)
npm create tauri-app@latest -- --template svelte-ts --manager npm
# CLI do Tauri
npm install -D @tauri-apps/cli@latest
# Dev
npm run tauri dev
# Build + instalador Windows (MSI/NSIS via bundler do Tauri)
npm run tauri build
```

Pré-requisitos Windows para o bundler: Microsoft C++ Build Tools (MSVC) e, para MSI, WiX Toolset (o Tauri baixa automaticamente quando necessário).

## Notes
- Projeto standalone: NÃO é app do AIOSON Play (`play_integration: false`). Não aplicar contrato Play (PORT, `/api/aioson-play`, auth-sdk, `VITE_AIOSON_*`).
- Alvo inicial: uso pessoal, Windows 11, monitoramento do drive `C:` (SSD).
- Objetivo: monitorar uso/espaço livre do `C:` e executar limpezas quando o espaço cair abaixo de um limite configurável (padrão citado no manifest: 5 GB).
- Alvos de limpeza previstos (manifest.json): WSL, Docker, logs e caches. As regras de limpeza concretas serão definidas no briefing/@product — não assumir antes.
- Aplicação instalável: instalador gerado pelo bundler do Tauri (MSI ou NSIS). Formato final, autostart com o Windows e necessidade de elevação (admin) para limpezas são decisões do @product/@planner.
- Preview no Play cobre só a camada web (Svelte); o app real roda com `npm run tauri dev`.
- Classificação SMALL confirmada: 1 usuário (0), integrações WSL + Docker (1), regras de limite/limpeza configuráveis (1).

## Conventions
- Language: pt-BR
- Code comments language: pt-BR
- Source code identifiers: English (paths, filenames, classes, functions, variables — product copy stays in the project language)
- Rust naming: snake_case (funções, variáveis, módulos), PascalCase (tipos, traits, enums); `cargo fmt` + `cargo clippy`
- TS/Svelte naming: camelCase (variáveis/funções), PascalCase (componentes)
- DB naming: snake_case
- JS/TS naming: camelCase
