# Browser walkthrough — resource-pressure-guard-prototype

- Verdict: **PASS** (91/91 steps executed ok)
- Target: file:///C:/dev/playapps/clean-dev/.aioson/briefings/resource-pressure-guard/prototype.html (file, scope prototype)
- Browser: Playwright Chromium (bundled) 159.0.8154.6
- Script: .aioson/briefings/resource-pressure-guard/walkthrough-prototype.json (sha256 d40e796c1752)
- Replay: `aioson browser:run . --script=.aioson/briefings/resource-pressure-guard/walkthrough-prototype.json --file=.aioson/briefings/resource-pressure-guard/prototype.html --slug=resource-pressure-guard --prototype`
- Artifacts: the folder holds this run only (2 file(s), 175 KB from the previous run cleared)

## Ids proven

| Id | Status | Steps | Error |
|---|---|---|---|
| PROM-001 | PASS | 1, 2, 13, 14 |  |
| PROM-014 | PASS | 2, 14, 70, 73 |  |
| PROM-015 | PASS | 2, 15 |  |
| PROM-008 | PASS | 4, 23, 24, 26, 29, 32, 52 |  |
| PROM-012 | PASS | 4, 17, 18, 22 |  |
| PROM-002 | PASS | 6, 19, 23, 32 |  |
| PROM-004 | PASS | 6, 19 |  |
| PROM-006 | PASS | 8, 46, 47, 50, 51, 90 |  |
| PROM-007 | PASS | 8, 47, 48 |  |
| PROM-017 | PASS | 8, 47, 48, 64, 74, 75, 77 |  |
| PROM-013 | PASS | 10, 20, 37, 38, 39, 40, 65 |  |
| PROM-018 | PASS | 10, 37, 43, 44 |  |
| PROM-005 | PASS | 16, 54, 57, 58, 85, 87, 89 |  |
| PROM-003 | PASS | 21, 22 |  |
| PROM-011 | PASS | 34, 80, 83 |  |
| PROM-010 | PASS | 59 |  |
| PROM-009 | PASS | 60, 61, 62, 67 |  |

## Production-path smoke (derived)

- Entry: file:///C:/dev/playapps/clean-dev/.aioson/briefings/resource-pressure-guard/prototype.html
- Trigger: click role=button[name="Próximo"]
- Real boundary: (no boundary step proven)
- State change: eval → waiting; eval → done; eval → waiting; eval → done; eval → #/saude?state=emergencia; eval → done; eval → #/saude?state=critico; eval → #/saude?state=emergencia; eval → #/saude?state=critico; eval → #/configuracoes; eval → false; eval → true; eval → #/bandeja
- Visible result: visible: role=dialog[name="Como funciona"]; page shows "Memória e CPU em tempo real"; page shows "O que o app já fez sozinho"; page shows "Quem está pesando"; page shows "Antes de sair"; page shows "Se a máquina for travar"; hidden: role=dialog[name="Como funciona"]; visible: role=heading[name="Saúde do PC"]; css=[data-aioson-id="pressure-ruler"] contains "memória crítico"; css=[data-aioson-id="pressure-ruler"] contains "CPU ≥ 90% há 2 min"; page shows "Memória em 91%."; visible: text=Iniciado por claude · sessão do aioson-play; visible: role=dialog[name="Pausar trabalho"]; css=[data-aioson-id="degrau-2"] contains "Retoma em"; visible: role=dialog[name="Encerrar processos esquecidos"]; disabled: css=[data-action="ask-kill"][data-id="t5"]; page shows "Protegido por padrão (CLI de agente)"; visible: text=/Encerrando playwright test em clean-dev em \d+ s/ >>first; visible: css=[data-aioson-id="session-note"]; css=[data-aioson-id="degrau-4"] contains "Cancelada por você"; visible: role=dialog[name="Ligar modo ausente"]; page shows "Apagar só o lixo regenerável do C:."; visible: css=[data-aioson-id="away-banner"]; css=[data-aioson-id="relief-ladder"] contains "Modo ausente:"; visible: role=dialog[name="Você voltou"]; hidden: css=[data-aioson-id="away-banner"]; visible: role=heading[name="Relatório da ausência"]; page shows "Antes da última parada"; page shows "Sugestão da IA"; visible: role=dialog[name="Sugestão da IA"]; page shows "Limpeza automática"; visible: css=[data-aioson-id="session-note"]; page shows "IA conselheira"; page shows "A atenção precisa ficar abaixo do crítico (90%)."; page shows "Configurações salvas."; page shows "Use o nome do executável"; css=.path-list contains "meu-servico.exe"; visible: css=[data-aioson-id="pressure-strip"]; visible: role=heading[name="Saúde do PC"]; visible: css=[data-aioson-id="tray-popover"]; visible: role=button[name="Estou saindo…"]

## Steps

| # | Action | Ids | Result | Detail | ms |
|---|---|---|---|---|---|
| 0 | goto |  | ok | navigated to file:///C:/dev/playapps/clean-dev/.aioson/briefings/resource-pressure-guard/prototype.html | 191 |
| 1 | expect | PROM-001 | ok | role=dialog[name="Como funciona"] is visible | 178 |
| 2 | expect | PROM-001, PROM-014, PROM-015 | ok | "Memória e CPU em tempo real" found 1× | 10 |
| 3 | click role=button[name="Próximo"] |  | ok | click role=button[name="Próximo"] | 73 |
| 4 | expect | PROM-008, PROM-012 | ok | "O que o app já fez sozinho" found 1× | 7 |
| 5 | click role=button[name="Próximo"] |  | ok | click role=button[name="Próximo"] | 64 |
| 6 | expect | PROM-002, PROM-004 | ok | "Quem está pesando" found 1× | 5 |
| 7 | click role=button[name="Próximo"] |  | ok | click role=button[name="Próximo"] | 41 |
| 8 | expect | PROM-006, PROM-007, PROM-017 | ok | "Antes de sair" found 2× | 5 |
| 9 | click role=button[name="Próximo"] |  | ok | click role=button[name="Próximo"] | 46 |
| 10 | expect | PROM-013, PROM-018 | ok | "Se a máquina for travar" found 1× | 7 |
| 11 | click role=button[name="Entendi"] |  | ok | click role=button[name="Entendi"] | 39 |
| 12 | expect |  | ok | role=dialog[name="Como funciona"] is not visible | 4 |
| 13 | expect | PROM-001 | ok | role=heading[name="Saúde do PC"] is visible | 4 |
| 14 | expect css=[data-aioson-id="pressure-ruler"] | PROM-001, PROM-014 | ok | text of css=[data-aioson-id="pressure-ruler"] (1): "pressão da máquina · agoraleitura a cada 2 s · 14:12:0491%memória críticoem uso29,0 de 31,9 GBcommit46,5 de 50,9 GBcpuCP…" | 29 |
| 15 | expect css=[data-aioson-id="pressure-ruler"] | PROM-015 | ok | text of css=[data-aioson-id="pressure-ruler"] (1): "pressão da máquina · agoraleitura a cada 2 s · 14:12:0491%memória críticoem uso29,0 de 31,9 GBcommit46,5 de 50,9 GBcpuCP…" | 4 |
| 16 | expect | PROM-005 | ok | "Memória em 91%." found 1× | 4 |
| 17 | click css=[data-aioson-id="degrau-1"] button | PROM-012 | ok | click css=[data-aioson-id="degrau-1"] button | 54 |
| 18 | eval | PROM-012 | ok | eval → waiting | 4 |
| 19 | click role=button[name="Detalhes de cargo build em aioson-play"] | PROM-002, PROM-004 | ok | click role=button[name="Detalhes de cargo build em aioson-play"] | 66 |
| 20 | expect | PROM-013 | ok | text=Iniciado por claude · sessão do aioson-play is visible | 7 |
| 21 | click role=button[name="Frear"][exact] | PROM-003 | ok | click role=button[name="Frear"][exact] | 83 |
| 22 | eval | PROM-003, PROM-012 | ok | eval → done | 3 |
| 23 | click role=button[name=/Pausar playwright test/] | PROM-002, PROM-008 | ok | click role=button[name=/Pausar playwright test/] | 65 |
| 24 | expect | PROM-008 | ok | role=dialog[name="Pausar trabalho"] is visible | 6 |
| 25 | click css=.modal [data-action="pause"] |  | ok | click css=.modal [data-action="pause"] | 73 |
| 26 | expect css=[data-aioson-id="degrau-2"] | PROM-008 | ok | text of css=[data-aioson-id="degrau-2"] (1): "2Pausa pausadoCom dois trabalhos pesados ao mesmo tempo, congela o mais novo até o outro terminar. No máximo 5 min.playw…" | 11 |
| 27 | click role=button[name="Retomar agora"] |  | ok | click role=button[name="Retomar agora"] | 94 |
| 28 | eval |  | ok | eval → waiting | 3 |
| 29 | click role=button[name=/Encerrar os 2/] | PROM-008 | ok | click role=button[name=/Encerrar os 2/] | 52 |
| 30 | expect |  | ok | role=dialog[name="Encerrar processos esquecidos"] is visible | 4 |
| 31 | click css=.modal [data-action="kill-stale"] |  | ok | click css=.modal [data-action="kill-stale"] | 63 |
| 32 | eval | PROM-002, PROM-008 | ok | eval → done | 2 |
| 33 | click role=button[name="Detalhes de claude em aioson-play"] |  | ok | click role=button[name="Detalhes de claude em aioson-play"] | 51 |
| 34 | expect | PROM-011 | ok | css=[data-action="ask-kill"][data-id="t5"] is disabled | 5 |
| 35 | expect |  | ok | "Protegido por padrão (CLI de agente)" found 1× | 4 |
| 36 | eval |  | ok | eval → #/saude?state=emergencia | 4 |
| 37 | expect | PROM-013, PROM-018 | ok | text=/Encerrando playwright test em clean-dev em \d+ s/ >>first is visible | 22 |
| 38 | click css=.wnote [data-action="emerg-now"] | PROM-013 | ok | click css=.wnote [data-action="emerg-now"] | 280 |
| 39 | expect | PROM-013 | ok | css=[data-aioson-id="session-note"] is visible | 4 |
| 40 | eval | PROM-013 | ok | eval → done | 2 |
| 41 | eval |  | ok | eval → #/saude?state=critico | 3 |
| 42 | eval |  | ok | eval → #/saude?state=emergencia | 12 |
| 43 | click css=.wnote [data-action="emerg-cancel"] | PROM-018 | ok | click css=.wnote [data-action="emerg-cancel"] | 303 |
| 44 | expect css=[data-aioson-id="degrau-4"] | PROM-018 | ok | text of css=[data-aioson-id="degrau-4"] (1): "4Emergência armadaEncerra o trabalho que está travando a máquina e avisa a sessão que o iniciou. Com você no PC, há 15 s…" | 7 |
| 45 | eval |  | ok | eval → #/saude?state=critico | 3 |
| 46 | click role=button[name="Estou saindo…"] | PROM-006 | ok | click role=button[name="Estou saindo…"] | 963 |
| 47 | expect | PROM-006, PROM-007, PROM-017 | ok | role=dialog[name="Ligar modo ausente"] is visible | 5 |
| 48 | expect | PROM-007, PROM-017 | ok | "Apagar só o lixo regenerável do C:." found 1× | 4 |
| 49 | click role=radio[name="4 h"] |  | ok | click role=radio[name="4 h"] | 34 |
| 50 | click role=button[name="Ligar modo ausente"] | PROM-006 | ok | click role=button[name="Ligar modo ausente"] | 3542 |
| 51 | expect | PROM-006 | ok | css=[data-aioson-id="away-banner"] is visible | 4 |
| 52 | expect css=[data-aioson-id="relief-ladder"] | PROM-008 | ok | text of css=[data-aioson-id="relief-ladder"] (1): "Escada de alívioepisódio de 14:09Modo ausente: os degraus 1 a 3 agem sozinhos, e a emergência também.1Freio aplicadoPrio…" | 6 |
| 53 | click role=button[name="Simular sua volta"] |  | ok | click role=button[name="Simular sua volta"] | 52 |
| 54 | expect | PROM-005 | ok | role=dialog[name="Você voltou"] is visible | 5 |
| 55 | click css=.modal [data-action="away-off"] |  | ok | click css=.modal [data-action="away-off"] | 55 |
| 56 | expect |  | ok | css=[data-aioson-id="away-banner"] is not visible | 4 |
| 57 | click role=link[name="Relatório da ausência"] | PROM-005 | ok | click role=link[name="Relatório da ausência"] | 51 |
| 58 | expect | PROM-005 | ok | role=heading[name="Relatório da ausência"] is visible | 121 |
| 59 | expect | PROM-010 | ok | "Antes da última parada" found 1× | 4 |
| 60 | expect | PROM-009 | ok | "Sugestão da IA" found 2× | 5 |
| 61 | click role=button[name="Ver como aplicar"] | PROM-009 | ok | click role=button[name="Ver como aplicar"] | 156 |
| 62 | expect | PROM-009 | ok | role=dialog[name="Sugestão da IA"] is visible | 4 |
| 63 | click css=.modal [data-action="modal-close"] |  | ok | click css=.modal [data-action="modal-close"] | 42 |
| 64 | expect | PROM-017 | ok | "Limpeza automática" found 1× | 6 |
| 65 | expect | PROM-013 | ok | css=[data-aioson-id="session-note"] is visible | 4 |
| 66 | eval |  | ok | eval → #/configuracoes | 4 |
| 67 | expect | PROM-009 | ok | "IA conselheira" found 1× | 7 |
| 68 | fill label=Atenção |  | ok | filled label=Atenção with "95" | 32 |
| 69 | click role=button[name="Salvar"] |  | ok | click role=button[name="Salvar"] | 5078 |
| 70 | expect | PROM-014 | ok | "A atenção precisa ficar abaixo do crítico (90%)." found 1× | 5 |
| 71 | fill label=Atenção |  | ok | filled label=Atenção with "80" | 14 |
| 72 | click role=button[name="Salvar"] |  | ok | click role=button[name="Salvar"] | 57 |
| 73 | expect | PROM-014 | ok | "Configurações salvas." found 1× | 4 |
| 74 | click role=switch[name="Limpeza automática do regenerável"] | PROM-017 | ok | click role=switch[name="Limpeza automática do regenerável"] | 52 |
| 75 | eval | PROM-017 | ok | eval → false | 3 |
| 76 | click role=switch[name="Limpeza automática do regenerável"] |  | ok | click role=switch[name="Limpeza automática do regenerável"] | 47 |
| 77 | eval | PROM-017 | ok | eval → true | 3 |
| 78 | fill label=Adicionar executável ou pasta |  | ok | filled label=Adicionar executável ou pasta with "abc" | 15 |
| 79 | click role=button[name="Adicionar"] |  | ok | click role=button[name="Adicionar"] | 63 |
| 80 | expect | PROM-011 | ok | "Use o nome do executável" found 1× | 4 |
| 81 | fill label=Adicionar executável ou pasta |  | ok | filled label=Adicionar executável ou pasta with "meu-servico.exe" | 13 |
| 82 | click role=button[name="Adicionar"] |  | ok | click role=button[name="Adicionar"] | 66 |
| 83 | expect css=.path-list | PROM-011 | ok | text of css=.path-list (1): "aioson-play.exe e WebViews do PlayembutidoClean Devembutidopostgres.exe · mysqld.exe · redis-server.exeembutido · bancos…" | 5 |
| 84 | click role=link[name="Painel"] >>first |  | ok | click role=link[name="Painel"] >>first | 47 |
| 85 | expect | PROM-005 | ok | css=[data-aioson-id="pressure-strip"] is visible | 110 |
| 86 | click css=[data-aioson-id="pressure-strip"] |  | ok | click css=[data-aioson-id="pressure-strip"] | 39 |
| 87 | expect | PROM-005 | ok | role=heading[name="Saúde do PC"] is visible | 121 |
| 88 | eval |  | ok | eval → #/bandeja | 3 |
| 89 | expect | PROM-005 | ok | css=[data-aioson-id="tray-popover"] is visible | 11 |
| 90 | expect | PROM-006 | ok | role=button[name="Estou saindo…"] is visible | 6 |

