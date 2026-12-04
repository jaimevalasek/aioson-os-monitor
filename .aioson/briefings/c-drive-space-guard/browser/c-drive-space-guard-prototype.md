# Browser walkthrough — c-drive-space-guard-prototype

- Verdict: **PASS** (73/73 steps executed ok)
- Target: file:///C:/dev/playapps/clean-dev/.aioson/briefings/c-drive-space-guard/prototype.html (file, scope prototype)
- Browser: Playwright Chromium (bundled) 151.0.7922.34
- Script: .aioson/briefings/c-drive-space-guard/walkthrough-prototype.json (sha256 1b9acb8b5028)
- Replay: `aioson browser:run . --script=.aioson/briefings/c-drive-space-guard/walkthrough-prototype.json --file=.aioson/briefings/c-drive-space-guard/prototype.html --slug=c-drive-space-guard --prototype`

## Ids proven

| Id | Status | Steps | Error |
|---|---|---|---|
| PROM-011 | PASS | 0, 71 |  |
| PROM-001 | PASS | 1, 12, 71 |  |
| PROM-007 | PASS | 3, 14 |  |
| PROM-009 | PASS | 5, 19, 20, 61 |  |
| PROM-010 | PASS | 7, 21, 22, 26, 27, 28, 29, 30, 31, 33, 35, 72 |  |
| PROM-005 | PASS | 9, 45, 46, 48, 49, 50, 51, 53, 54, 55, 57, 59 |  |
| PROM-002 | PASS | 13 |  |
| PROM-003 | PASS | 14, 18 |  |
| PROM-006 | PASS | 15, 16 |  |
| PROM-008 | PASS | 23, 24, 25, 33, 36, 37, 39, 40, 41 |  |
| PROM-004 | PASS | 51 |  |
| PROM-012 | PASS | 63, 65, 68, 69 |  |

## Production-path smoke (derived)

- Entry: file:///C:/dev/playapps/clean-dev/.aioson/briefings/c-drive-space-guard/prototype.html
- Trigger: click role=button[name="Próximo"]
- Real boundary: (no boundary step proven)
- State change: eval → false; eval → #/quarentena; eval → #/docker; eval → #/revisao?state=ai-off; eval → #/config; eval → #/bandeja?state=critico
- Visible result: visible: role=dialog[name="A régua do C:"]; page shows "De onde vem o lixo"; page shows "A IA explica cada item"; page shows "Nada sai sem você"; page shows "O maior ocupante: Docker"; hidden: role=dialog[name="O maior ocupante: Docker"]; visible: role=heading[name="Espaço do C:"]; page shows "Lista pronta"; page shows "Maiores fontes no C:"; page shows "Filtrado por fonte: pnpm-store"; visible: role=heading[name="Regenerável"]; page shows "Próximo cargo build recompila tudo"; page shows "8 itens · 9,5 GB"; page shows "9 itens · 13,7 GB"; page shows "1 quarentena"; visible: role=dialog[name=/Limpar 9 itens/]; page shows "Não dá para desfazer."; hidden: role=dialog[name=/Limpar 9 itens/]; page shows "9 itens · 13,7 GB"; page shows "pulado: o projeto ficou ativo"; page shows "na quarentena"; page shows "liberados no C:"; visible: role=heading[name="Quarentena"]; visible: role=dialog[name=/Restaurar/]; hidden: role=dialog[name=/Restaurar/]; page shows "docker_data.vhdx"; page shows "O C: ainda não mudou"; visible: role=dialog[name="Parar o Docker e o WSL agora?"]; page shows "Permissão de administrador recusada"; page shows "Mover o disco do Docker para o D:"; page shows "Revisão por IA indisponível"; page shows "precisa ser menor que o aviso"; page shows "Configurações salvas."; page shows "C: abaixo de"; page shows "Nada é apagado sem você."

## Steps

| # | Action | Ids | Result | Detail | ms |
|---|---|---|---|---|---|
| 0 | goto | PROM-011 | ok | navigated to file:///C:/dev/playapps/clean-dev/.aioson/briefings/c-drive-space-guard/prototype.html | 429 |
| 1 | expect | PROM-001 | ok | role=dialog[name="A régua do C:"] is visible | 263 |
| 2 | click role=button[name="Próximo"] |  | ok | click role=button[name="Próximo"] | 48 |
| 3 | expect | PROM-007 | ok | "De onde vem o lixo" found 1× | 4 |
| 4 | click role=button[name="Próximo"] |  | ok | click role=button[name="Próximo"] | 43 |
| 5 | expect | PROM-009 | ok | "A IA explica cada item" found 1× | 121 |
| 6 | click role=button[name="Próximo"] |  | ok | click role=button[name="Próximo"] | 47 |
| 7 | expect | PROM-010 | ok | "Nada sai sem você" found 2× | 4 |
| 8 | click role=button[name="Próximo"] |  | ok | click role=button[name="Próximo"] | 46 |
| 9 | expect | PROM-005 | ok | "O maior ocupante: Docker" found 1× | 111 |
| 10 | click role=button[name="Começar"] |  | ok | click role=button[name="Começar"] | 37 |
| 11 | expect |  | ok | role=dialog[name="O maior ocupante: Docker"] is not visible | 3 |
| 12 | expect | PROM-001 | ok | role=heading[name="Espaço do C:"] is visible | 106 |
| 13 | expect | PROM-002 | ok | "Lista pronta" found 1× | 2 |
| 14 | expect | PROM-003, PROM-007 | ok | "Maiores fontes no C:" found 1× | 3 |
| 15 | click role=button[name=/Store do pnpm/] | PROM-006 | ok | click role=button[name=/Store do pnpm/] | 239 |
| 16 | expect | PROM-006 | ok | "Filtrado por fonte: pnpm-store" found 1× | 120 |
| 17 | click role=button[name="Ver tudo"] |  | ok | click role=button[name="Ver tudo"] | 265 |
| 18 | expect | PROM-003 | ok | role=heading[name="Regenerável"] is visible | 3 |
| 19 | click role=button[name=/Ver detalhe de .*src-tauri.target/] | PROM-009 | ok | click role=button[name=/Ver detalhe de .*src-tauri.target/] | 46 |
| 20 | expect | PROM-009 | ok | "Próximo cargo build recompila tudo" found 1× | 3 |
| 21 | eval | PROM-010 | ok | eval → false | 7 |
| 22 | expect | PROM-010 | ok | "8 itens · 9,5 GB" found 1× | 4 |
| 23 | click role=checkbox[name=/codex.sessions/] | PROM-008 | ok | click role=checkbox[name=/codex.sessions/] | 36 |
| 24 | expect | PROM-008 | ok | "9 itens · 13,7 GB" found 1× | 4 |
| 25 | expect | PROM-008 | ok | "1 quarentena" found 1× | 6 |
| 26 | click role=button[name="Revisar e confirmar"] | PROM-010 | ok | click role=button[name="Revisar e confirmar"] | 40 |
| 27 | expect | PROM-010 | ok | role=dialog[name=/Limpar 9 itens/] is visible | 3 |
| 28 | expect | PROM-010 | ok | "Não dá para desfazer." found 1× | 4 |
| 29 | press | PROM-010 | ok | pressed Escape | 3 |
| 30 | expect | PROM-010 | ok | role=dialog[name=/Limpar 9 itens/] is not visible | 2 |
| 31 | expect | PROM-010 | ok | "9 itens · 13,7 GB" found 1× | 2 |
| 32 | click role=button[name="Revisar e confirmar"] |  | ok | click role=button[name="Revisar e confirmar"] | 30 |
| 33 | click role=button[name="Limpar 13,7 GB"] | PROM-008, PROM-010 | ok | click role=button[name="Limpar 13,7 GB"] | 59 |
| 34 | wait |  | ok | "Limpeza concluída" appeared | 12624 |
| 35 | expect | PROM-010 | ok | "pulado: o projeto ficou ativo" found 1× | 3 |
| 36 | expect | PROM-008 | ok | "na quarentena" found 1× | 2 |
| 37 | expect | PROM-008 | ok | "liberados no C:" found 2× | 2 |
| 38 | eval |  | ok | eval → #/quarentena | 2 |
| 39 | expect | PROM-008 | ok | role=heading[name="Quarentena"] is visible | 8 |
| 40 | click role=button[name="Restaurar"] >>first | PROM-008 | ok | click role=button[name="Restaurar"] >>first | 251 |
| 41 | expect | PROM-008 | ok | role=dialog[name=/Restaurar/] is visible | 2 |
| 42 | click role=button[name="Cancelar"] |  | ok | click role=button[name="Cancelar"] | 30 |
| 43 | expect |  | ok | role=dialog[name=/Restaurar/] is not visible | 2 |
| 44 | eval |  | ok | eval → #/docker | 2 |
| 45 | expect | PROM-005 | ok | "docker_data.vhdx" found 1× | 6 |
| 46 | click role=button[name=/^Limpar .* dentro do Docker$/] | PROM-005 | ok | click role=button[name=/^Limpar .* dentro do Docker$/] | 256 |
| 47 | wait |  | ok | "liberados dentro do disco virtual" appeared | 2889 |
| 48 | expect | PROM-005 | ok | "O C: ainda não mudou" found 1× | 3 |
| 49 | click role=button[name="Parar o Docker…"] | PROM-005 | ok | click role=button[name="Parar o Docker…"] | 23 |
| 50 | expect | PROM-005 | ok | role=dialog[name="Parar o Docker e o WSL agora?"] is visible | 2 |
| 51 | click role=button[name="Parar 8 containers"] | PROM-004, PROM-005 | ok | click role=button[name="Parar 8 containers"] | 34 |
| 52 | wait role=button[name="Compactar o disco virtual"] |  | ok | role=button[name="Compactar o disco virtual"] is visible | 2349 |
| 53 | click role=button[name="Compactar o disco virtual"] | PROM-005 | ok | click role=button[name="Compactar o disco virtual"] | 28 |
| 54 | click role=button[name="Não"][exact] | PROM-005 | ok | click role=button[name="Não"][exact] | 38 |
| 55 | expect | PROM-005 | ok | "Permissão de administrador recusada" found 1× | 1 |
| 56 | click role=button[name="Tentar de novo"] |  | ok | click role=button[name="Tentar de novo"] | 30 |
| 57 | click role=button[name="Sim"][exact] | PROM-005 | ok | click role=button[name="Sim"][exact] | 36 |
| 58 | wait |  | ok | "O C: ganhou" appeared | 3408 |
| 59 | expect | PROM-005 | ok | "Mover o disco do Docker para o D:" found 1× | 2 |
| 60 | eval |  | ok | eval → #/revisao?state=ai-off | 3 |
| 61 | expect | PROM-009 | ok | "Revisão por IA indisponível" found 1× | 9 |
| 62 | eval |  | ok | eval → #/config | 2 |
| 63 | fill label=Crítico | PROM-012 | ok | filled label=Crítico with "20" | 25 |
| 64 | press |  | ok | pressed Tab | 2 |
| 65 | expect | PROM-012 | ok | "precisa ser menor que o aviso" found 1× | 113 |
| 66 | fill label=Crítico |  | ok | filled label=Crítico with "4,5" | 12 |
| 67 | press |  | ok | pressed Tab | 4 |
| 68 | click role=button[name="Salvar configurações"] | PROM-012 | ok | click role=button[name="Salvar configurações"] | 239 |
| 69 | expect | PROM-012 | ok | "Configurações salvas." found 1× | 1 |
| 70 | eval |  | ok | eval → #/bandeja?state=critico | 2 |
| 71 | expect | PROM-001, PROM-011 | ok | "C: abaixo de" found 2× | 16 |
| 72 | expect | PROM-010 | ok | "Nada é apagado sem você." found 2× | 4 |

