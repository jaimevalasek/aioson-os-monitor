// Lançador do binário de release para os smokes de runtime: abre o aioson-os-monitor.exe com uma pasta de
// dados própria e o CDP do WebView2 numa porta fixa, e acha as janelas pela rota.
import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { chromium, expect, type Browser, type Page } from '@playwright/test';

export const EXE = resolve('src-tauri/target/release/aioson-os-monitor.exe');
// 9222 costuma estar ocupada por outros apps WebView2/Chromium na máquina; o smoke usa uma porta própria.
export const CDP_PORT = Number(process.env.AIOSON_OS_MONITOR_E2E_CDP_PORT ?? 9333);

/** Keep the fixture's catalog and cache paths away from the owner's real data. */
export function scanProfile(root: string) {
  const programs = join(root, 'Program Files');
  const env = {
    USERPROFILE: root, APPDATA: join(root, 'AppData', 'Roaming'), LOCALAPPDATA: join(root, 'AppData', 'Local'),
    CARGO_HOME: join(root, '.cargo'), RUSTUP_HOME: join(root, '.rustup'),
    CODEX_HOME: join(root, '.codex'), CLAUDE_CONFIG_DIR: join(root, '.claude'),
    ProgramFiles: programs, ProgramW6432: programs, 'ProgramFiles(x86)': programs,
    AIOSON_OS_MONITOR_AGENT_HOME: root, AIOSON_OS_MONITOR_PLAY_ROOT_PID: '4294967295',
  };
  for (const dir of [env.APPDATA, env.LOCALAPPDATA, programs]) mkdirSync(dir, { recursive: true });
  return env;
}

export interface RunningApp {
  proc: ChildProcess;
  browser: Browser;
  dataDir: string;
  page(pathname: string): Promise<Page>;
}

export async function waitForCdp(): Promise<void> {
  const deadline = Date.now() + 30_000;
  while (Date.now() < deadline) {
    try {
      const res = await fetch(`http://127.0.0.1:${CDP_PORT}/json/version`);
      if (res.ok) return;
    } catch {
      // ainda subindo
    }
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error(`CDP do WebView2 não respondeu na porta ${CDP_PORT}`);
}

/**
 * A limpeza automática do regenerável vem ligada no app (AC-PG-51) e, num cruzamento do aviso,
 * apagaria o lixo real desta máquina (temp, caches das ferramentas). Os smokes só a ligam quando
 * pedem `"autoClean": true` no `pressure.json`, e então com as pastas do usuário numa sandbox.
 */
function keepAutoCleanOffUnlessAsked(dataDir: string): void {
  const file = join(dataDir, 'pressure.json');
  let config: Record<string, unknown> = {};
  if (existsSync(file)) {
    try {
      config = JSON.parse(readFileSync(file, 'utf8'));
    } catch {
      return; // arquivo ilegível de propósito: o app usa os padrões e o teste decide
    }
  }
  if (!('autoClean' in config)) writeFileSync(file, JSON.stringify({ ...config, autoClean: false }));
}

/** O tour de primeira abertura (AC-47) cobriria a tela de todo teste: só o teste do tour o pede. */
function skipTourUnlessAsked(dataDir: string): void {
  const file = join(dataDir, 'tour.json');
  if (!existsSync(file)) writeFileSync(file, JSON.stringify({ done: true }));
}

/**
 * `settings`: objeto gravado como JSON, ou o texto cru do arquivo. Um objeto sem `aiProvider` grava
 * "Sem IA": as varreduras dos testes não chamam a CLI real (os testes da IA escolhem o provedor).
 * `dataFiles`: outros arquivos deixados na pasta de dados antes de abrir (ex.: o diário de um lote
 * interrompido). `env`: variáveis que substituem as do processo (ex.: um PATH sem as CLIs).
 * `reuseDataDir`: reabre com a pasta de dados de uma execução morta (recuperação ao iniciar).
 * `args`: argumentos do executável (ex.: `--minimized`, como o início com o Windows abre o app).
 */
export async function launchApp(
  settings?: Record<string, unknown> | string,
  dataFiles: Record<string, string> = {},
  env: Record<string, string> = {},
  reuseDataDir?: string,
  args: string[] = [],
): Promise<RunningApp> {
  expect(existsSync(EXE), `binário de release ausente: ${EXE} (rode npm run tauri build)`).toBe(true);
  const dataDir = reuseDataDir ?? mkdtempSync(join(tmpdir(), 'aioson-os-monitor-e2e-'));
  if (settings !== undefined) {
    // Os textos esperados pelos smokes são pt-BR: o idioma do Windows de quem roda não decide o
    // resultado (os testes de idioma pedem o seu com `language`).
    const text = typeof settings === 'string' ? settings : JSON.stringify({ aiProvider: 'none', language: 'pt-BR', ...settings });
    writeFileSync(join(dataDir, 'settings.json'), text);
  }
  for (const [name, text] of Object.entries(dataFiles)) writeFileSync(join(dataDir, name), text);
  keepAutoCleanOffUnlessAsked(dataDir);
  skipTourUnlessAsked(dataDir);
  const proc = spawn(EXE, args, {
    env: {
      ...process.env,
      AIOSON_OS_MONITOR_DATA_DIR: dataDir,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${CDP_PORT}`,
      ...env,
    },
    stdio: 'ignore',
  });
  await waitForCdp();
  const browser = await chromium.connectOverCDP(`http://127.0.0.1:${CDP_PORT}`);
  const page = async (pathname: string): Promise<Page> => {
    const deadline = Date.now() + 20_000;
    while (Date.now() < deadline) {
      const found = browser
        .contexts()
        .flatMap((c) => c.pages())
        .find((p) => {
          try {
            return new URL(p.url()).pathname === pathname;
          } catch {
            return false;
          }
        });
      if (found) return found;
      await new Promise((r) => setTimeout(r, 250));
    }
    throw new Error(`janela com a rota ${pathname} não encontrada`);
  };
  return { proc, browser, dataDir, page };
}

/** Link da navegação principal (o Painel também tem links para as mesmas telas). */
export function navLink(page: Page, label: string) {
  return page.getByRole('navigation', { name: 'Navegação principal' }).getByRole('link', { name: label, exact: true });
}

/** Comando do backend chamado pela própria janela (mesmo caminho do `invoke` da interface). */
export function invokeIn<T>(page: Page, command: string): Promise<T> {
  return page.evaluate(
    (cmd) =>
      (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string) => Promise<unknown> } }).__TAURI_INTERNALS__.invoke(cmd),
    command,
  ) as Promise<T>;
}

/** Mata o app à força (como o Gerenciador de Tarefas), sem apagar a pasta de dados. */
export async function killApp(app: RunningApp): Promise<void> {
  await app.browser.close().catch(() => undefined);
  if (app.proc.pid) {
    try {
      execFileSync('taskkill', ['/PID', String(app.proc.pid), '/T', '/F'], { stdio: 'ignore' });
    } catch {
      // já encerrado
    }
  }
  await new Promise((r) => setTimeout(r, 1000));
}

export async function stopApp(app: RunningApp): Promise<void> {
  await killApp(app);
  rmSync(app.dataDir, { recursive: true, force: true });
}
