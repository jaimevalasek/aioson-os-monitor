import { execFileSync, spawn } from 'node:child_process';
import { cpus } from 'node:os';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { EXE, invokeIn, killApp, launchApp, navLink, scanProfile, stopApp, type RunningApp } from './release-app';

const GB = 1024 ** 3;

/** Espaço livre do C: pelo PowerShell, independente do app (oráculo do critério de pronto). */
function freeGbFromPowerShell(): number {
  const out = execFileSync('powershell', ['-NoProfile', '-Command', '(Get-PSDrive C).Free'], { encoding: 'utf8' });
  return Number(out.trim()) / GB;
}

/** Estados do AC-01: saudável com `warning` ou mais, aviso abaixo de `warning`, crítico abaixo de `critical`. */
function expectedState(freeGb: number, warning: number, critical: number): string {
  if (freeGb < critical) return 'critical';
  if (freeGb < warning) return 'warning';
  return 'healthy';
}

/**
 * Aviso e crítico abaixo do espaço livre de qualquer máquina de teste. Com os padrões (15 GB), um C: cheio
 * faz a abertura contar como cruzamento (AC-03), e a análise automática disputaria a análise pedida pelo
 * teste ou a medição de CPU ociosa. Só os testes sobre o aviso usam os padrões ou o seu próprio valor.
 */
const QUIET_THRESHOLDS = { warningGb: 2, criticalGb: 1 };

interface ScanState {
  status: 'idle' | 'scanning';
  report: { startedAtMs: number; trigger: string } | null;
}

/** Valor da entrada "Aioson OS Monitor" no Run do usuário (o que o Windows abre no login), ou null. */
function windowsStartEntry(): string | null {
  const script = "(Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).'Aioson OS Monitor'";
  const out = execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' }).trim();
  return out === '' ? null : out;
}

function isWindowVisible(page: Page, label: string): Promise<boolean> {
  return page.evaluate(
    (l) =>
      (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<boolean> } }).__TAURI_INTERNALS__.invoke(
        'plugin:window|is_visible',
        { label: l },
      ),
    label,
  );
}

function scanState(page: Page): Promise<ScanState> {
  return invokeIn<ScanState>(page, 'get_scan_snapshot');
}

test.describe('Aioson OS Monitor release binary', () => {
  test('AC-01 AC-06 opens on the Painel with the real free space of C: on the ruler and empty widgets', async () => {
    // Padrões do app, com a quarentena num destino vazio: a quarentena real do dono não entra no teste.
    const quarantine = tempQuarantineDir('boot');
    const app = await launchApp({ quarantineDir: quarantine });
    try {
      const main = await app.page('/');
      await expect(main).toHaveTitle('Aioson OS Monitor');
      const brand = main.getByRole('link', { name: 'Aioson OS Monitor, painel', exact: true });
      await expect(brand).toContainText('Aioson OS Monitor');
      const tray = await app.page('/tray');
      await expect(tray.getByRole('dialog', { name: 'Aioson OS Monitor na bandeja' })).toHaveCount(1);
      const ruler = main.locator('[data-aioson-id="disk-ruler"]');
      await expect(ruler).toBeVisible();

      const oracleGb = freeGbFromPowerShell();
      const shownGb = Number(await main.locator('[data-aioson-id="free-now"]').getAttribute('data-free-gb'));
      expect(Math.abs(shownGb - oracleGb)).toBeLessThan(0.1);

      const state = expectedState(oracleGb, 15, 5);
      await expect(main.locator('[data-aioson-id="disk-state"]')).toHaveAttribute('data-disk-state', state);
      await expect(ruler).toContainText('aviso 15 GB · crítico 5 GB');
      await expect(ruler).toContainText('a cada 60 s');

      // As fontes da identidade são entregues pelo app (não caem no fallback do sistema).
      const fonts = await main.evaluate(async () => {
        await document.fonts.ready;
        return {
          inter: document.fonts.check('600 16px "Inter Variable"'),
          mono: document.fonts.check('12px "JetBrains Mono Variable"'),
          loaded: [...document.fonts].filter((f) => f.status === 'loaded').map((f) => f.family),
        };
      });
      expect(fonts.inter && fonts.mono, JSON.stringify(fonts)).toBe(true);
      expect(fonts.loaded.join(','), JSON.stringify(fonts)).toMatch(/Inter Variable/);

      // RG-boot: o binário responde ao comando de estado.
      const status = await main.evaluate(() =>
        (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string) => Promise<Record<string, unknown>> } })
          .__TAURI_INTERNALS__.invoke('get_disk_status'),
      );
      expect(status.state).toBe(state);
      expect(Math.abs(Number(status.freeBytes) / GB - oracleGb)).toBeLessThan(0.1);
      expect(status.intervalSecs).toBe(60);

      // O estado da abertura depende do C: real desta máquina. Saudável: os widgets da análise ficam vazios,
      // com "Analisar agora", e nada roda sozinho (RULE-08). Abaixo do aviso, abrir conta como cruzamento e a
      // análise automática já começou (AC-03): esses widgets e a Revisão deixam o estado vazio.
      const healthy = state === 'healthy';
      for (const id of ['widget-quarantine', 'widget-last-cleanup']) {
        await expect(main.locator(`[data-aioson-id="${id}"]`)).toHaveAttribute('data-state', 'empty');
      }
      if (healthy) {
        for (const id of ['widget-attention', 'widget-sources']) {
          await expect(main.locator(`[data-aioson-id="${id}"]`)).toHaveAttribute('data-state', 'empty');
        }
        const scanNow = main.locator('[data-aioson-id="widget-sources"]').getByRole('button', { name: 'Analisar agora' });
        await expect(scanNow).toBeEnabled();
      } else {
        await expect
          .poll(async () => {
            const scan = await scanState(main);
            return scan.status === 'scanning' || scan.report?.trigger === 'warning';
          }, { timeout: 30_000 })
          .toBe(true);
      }

      // A navegação leva a todas as telas, cada uma com o seu estado vazio.
      const screens: Array<[string, string, string]> = [
        ...(healthy ? [['Revisão', '/review', 'Nenhuma análise ainda.'] as [string, string, string]] : []),
        ['Quarentena', '/quarantine', 'A quarentena está vazia.'],
        ['Histórico', '/history', 'Nenhuma limpeza ainda.'],
      ];
      for (const [label, path, emptyText] of screens) {
        await navLink(main, label).click();
        await expect(main).toHaveURL(new RegExp(`${path}$`));
        await expect(main.locator('#view [data-state="empty"]')).toContainText(emptyText);
      }
      await navLink(main, 'Docker').click();
      await expect(main).toHaveURL(/\/docker$/);
      await expect(main.getByRole('heading', { level: 1, name: 'Disco do Docker' })).toBeVisible();
      await navLink(main, 'Configurações').click();
      await expect(main.getByLabel('Aviso', { exact: true })).toHaveValue('15');
      await expect(main.getByLabel('Ler o espaço a cada')).toHaveValue('60');
      // Saudável na abertura: nenhuma análise automática (RULE-08).
      if (healthy) expect((await scanState(main)).report).toBeNull();
    } finally {
      await stopApp(app);
      rmSync(quarantine, { recursive: true, force: true });
    }
  });

  test('AC-01 AC-04 lowering the free-space margin in the settings file switches the state and the tray popover', async () => {
    const freeGb = freeGbFromPowerShell();
    // Aviso acima do espaço livre atual (o mesmo disco passa a "aviso"); só um campo: o resto vem dos padrões.
    const warning = Math.ceil(freeGb) + 10;
    const app = await launchApp({ warningGb: warning });
    try {
      const main = await app.page('/');
      await expect(main.locator('[data-aioson-id="disk-state"]')).toHaveAttribute('data-disk-state', 'warning');
      await expect(main.locator('[data-aioson-id="disk-ruler"]')).toContainText(`aviso ${warning} GB · crítico 5 GB`);

      const tray = await app.page('/tray');
      const popover = tray.locator('[data-aioson-id="tray-popover"]');
      await expect(popover.locator('[data-disk-state]')).toHaveAttribute('data-disk-state', 'warning');
      await expect(popover.locator('.pnum')).toHaveText(/^\d+,\d$/);
      // Abrir o app já abaixo do aviso conta como cruzamento: a análise automática começou (AC-03).
      await expect.poll(async () => {
        const scan = await scanState(main);
        return scan.status === 'scanning' || scan.report?.trigger === 'warning';
      }).toBe(true);
      await expect(popover.locator('[data-aioson-id="tray-summary"]')).toHaveText(/Analisando o C:…|Lista pronta/);

      // "Abrir o painel" no popover leva a janela principal ao Painel.
      await navLink(main, 'Histórico').click();
      await expect(main).toHaveURL(/\/history$/);
      await popover.getByRole('button', { name: 'Abrir o painel' }).click();
      await expect(main).toHaveURL(/\/$/);
      await expect(tray).toHaveURL(/\/tray$/);
    } finally {
      await stopApp(app);
    }

    const critical = Math.ceil(freeGb) + 5;
    const criticalApp = await launchApp({ warningGb: critical + 10, criticalGb: critical });
    try {
      const main = await criticalApp.page('/');
      await expect(main.locator('[data-aioson-id="disk-state"]')).toHaveAttribute('data-disk-state', 'critical');
      const tray = await criticalApp.page('/tray');
      await expect(tray.locator('[data-aioson-id="tray-popover"] [data-disk-state]')).toHaveAttribute('data-disk-state', 'critical');
      // Abrir direto no crítico: a análise automática sai com o gatilho "crítico".
      await expect.poll(async () => {
        const scan = await scanState(main);
        return scan.status === 'scanning' || scan.report?.trigger === 'critical';
      }).toBe(true);
    } finally {
      await stopApp(criticalApp);
    }
  });

  test('AC-01 an unreadable settings file falls back to the defaults and warns without rewriting it', async () => {
    const brokenText = '{ isto não é json';
    const app = await launchApp(brokenText);
    try {
      const main = await app.page('/');
      await expect(main.locator('[data-aioson-id="toast"]')).toContainText('usando os padrões');
      await expect(main.locator('[data-aioson-id="disk-ruler"]')).toContainText('aviso 15 GB · crítico 5 GB');
      expect(readFileSync(join(app.dataDir, 'settings.json'), 'utf8')).toBe(brokenText);
    } finally {
      await stopApp(app);
    }
  });
});

// ---------------------------------------------------------------------------------------------
// Fase 5: Configurações valem na hora e o cruzamento do aviso dispara uma análise automática.
// ---------------------------------------------------------------------------------------------

test.describe('Aioson OS Monitor settings', () => {
  test('AC-46 removing a scan root needs confirmation and leaves its files intact', async ({}, testInfo) => {
    const root = testInfo.outputPath('extra');
    mkdirSync(root, { recursive: true });
    const marker = join(root, 'keep.txt');
    writeFileSync(marker, 'keep');
    const app = await launchApp({ scanRoots: [], warningGb: 2, criticalGb: 1 });
    try {
      const main = await app.page('/');
      await navLink(main, 'Configurações').click();
      const roots = main.locator('[data-aioson-id="scan-roots"]');
      const savedRoots = () => JSON.parse(readFileSync(join(app.dataDir, 'settings.json'), 'utf8')).scanRoots;
      await main.getByLabel('Adicionar raiz').fill(root);
      await main.getByRole('button', { name: 'Adicionar', exact: true }).click();
      await expect(roots).toContainText(root);
      const remove = roots.getByRole('button', { name: 'Remover' });
      const dialog = main.getByRole('dialog', { name: `Remover ${root} da análise?` });
      await remove.click();
      await expect(dialog.getByRole('button', { name: 'Cancelar' })).toBeFocused();
      await main.keyboard.press('Escape');
      await expect(remove).toBeFocused();
      expect(savedRoots()).toContain(root);
      await remove.click();
      await dialog.getByRole('button', { name: 'Cancelar' }).click();
      await expect(dialog).toBeHidden();
      expect(savedRoots()).toContain(root);
      await remove.click();
      await dialog.getByRole('button', { name: 'Remover da análise' }).click();
      await expect(roots).not.toContainText(root);
      expect(savedRoots()).not.toContain(root);
      expect(readFileSync(marker, 'utf8')).toBe('keep');
    } finally {
      await stopApp(app);
    }
  });

  test('AC-03 AC-44 AC-45 AC-46 AC-56 saving the warning above the free space switches the state at once and starts one automatic analysis', async () => {
    test.setTimeout(300_000);
    const freeGb = freeGbFromPowerShell();
    // Raiz vazia: a análise automática lê só o catálogo, e o teste não depende do C:\dev real.
    const emptyRoot = resolve('test-results', `e2e-settings-root-${Date.now()}`);
    mkdirSync(emptyRoot, { recursive: true });
    const app = await launchApp({ scanRoots: [emptyRoot] });
    try {
      const main = await app.page('/');
      await expect(main.locator('[data-aioson-id="disk-state"]')).toHaveAttribute('data-disk-state', expectedState(freeGb, 15, 5));
      await navLink(main, 'Configurações').click();
      const form = main.locator('[data-aioson-id="settings-form"]');
      const warning = form.getByLabel('Aviso', { exact: true });
      const critical = form.getByLabel('Crítico', { exact: true });
      const interval = form.getByLabel('Ler o espaço a cada');
      await expect(warning).toHaveValue('15');
      await expect(critical).toHaveValue('5');

      // Inválido: erro no campo com a faixa e aria-invalid; o salvar não grava (AC-44, RULE-12).
      await critical.fill('20');
      await critical.blur();
      await expect(critical).toHaveAttribute('aria-invalid', 'true');
      await expect(form).toContainText('O crítico (20 GB) precisa ser menor que o aviso (15 GB).');
      await interval.fill('5');
      await interval.blur();
      await expect(form).toContainText('Use de 10 a 3600 segundos.');
      await form.getByRole('button', { name: 'Salvar configurações' }).click();
      await expect(critical).toBeFocused();
      expect(existsSync(join(app.dataDir, 'settings.json')) && readFileSync(join(app.dataDir, 'settings.json'), 'utf8')).not.toContain('"criticalGb": 20');

      // Válido: aviso acima do espaço livre, máscara com ponto virando vírgula, leitura a cada 10 s.
      const warningGb = Math.ceil(freeGb) + 10;
      await warning.fill(`${warningGb}.5`);
      await expect(warning).toHaveValue(`${warningGb},5`);
      await critical.fill('5');
      await interval.fill('10');
      await interval.blur();
      await form.getByRole('button', { name: 'Salvar configurações' }).click();
      await expect(main.locator('[data-aioson-id="toast-action"]').filter({ hasText: 'Configurações salvas.' })).toBeVisible();
      const saved = JSON.parse(readFileSync(join(app.dataDir, 'settings.json'), 'utf8'));
      expect(saved).toMatchObject({ version: 1, warningGb: warningGb + 0.5, criticalGb: 5, readIntervalSecs: 10 });

      // Vale na hora, sem esperar o intervalo antigo de 60 s: estado, régua e bandeja.
      const savedAt = Date.now();
      await expect(main.locator('#top-state .chip')).toHaveText(/aviso/, { timeout: 5_000 });
      const tray = await app.page('/tray');
      await expect(tray.locator('[data-aioson-id="tray-popover"] [data-disk-state]')).toHaveAttribute('data-disk-state', 'warning', { timeout: 5_000 });
      expect(Date.now() - savedAt).toBeLessThan(10_000);
      const status = await invokeIn<{ warningGb: number; intervalSecs: number; state: string }>(main, 'get_disk_status');
      expect(status).toMatchObject({ warningGb: warningGb + 0.5, intervalSecs: 10, state: 'warning' });

      // Uma análise automática, com o gatilho "aviso" (AC-03).
      await expect.poll(async () => (await scanState(main)).report?.trigger ?? (await scanState(main)).status, { timeout: 180_000, intervals: [1_000] }).toBe('warning');
      await expect.poll(async () => (await scanState(main)).status, { timeout: 180_000, intervals: [1_000] }).toBe('idle');
      const first = (await scanState(main)).report?.startedAtMs;
      // O Painel mostra a lista pronta e quem pediu a análise.
      await navLink(main, 'Painel').click();
      await expect(main.locator('[data-aioson-id="scan-origin"]')).toContainText('ao cruzar o aviso');
      await navLink(main, 'Configurações').click();
      // Leituras seguintes (a cada 10 s) ainda abaixo do aviso não disparam outra.
      await main.waitForTimeout(25_000);
      const after = await scanState(main);
      expect(after.status).toBe('idle');
      expect(after.report?.startedAtMs).toBe(first);

      // "Voltar aos padrões" devolve os padrões ao formulário antes de salvar; salvar volta ao saudável.
      await form.getByRole('button', { name: 'Voltar aos padrões' }).click();
      await expect(warning).toHaveValue('15');
      await expect(interval).toHaveValue('60');
      expect(JSON.parse(readFileSync(join(app.dataDir, 'settings.json'), 'utf8')).warningGb).toBe(warningGb + 0.5);
      await form.getByRole('button', { name: 'Salvar configurações' }).click();
      await expect(main.locator('#top-state .chip')).toHaveText(new RegExp(expectedState(freeGb, 15, 5) === 'healthy' ? 'saudável' : 'aviso'), { timeout: 5_000 });

      // Caminho protegido com curinga: adicionar e remover pelo formulário, com o modal (AC-46, AC-56).
      const protectedList = form.getByRole('list', { name: 'Caminhos protegidos' });
      await expect(protectedList.locator('li[data-builtin="true"]').first()).toContainText('embutido');
      await expect(protectedList.locator('li[data-builtin="true"] button')).toHaveCount(0);
      const pattern = String.raw`**\e2e-backups`;
      await form.getByLabel('Proteger caminho').fill(pattern);
      await form.getByRole('button', { name: 'Proteger', exact: true }).click();
      await expect(protectedList.locator(`li[data-protected="${pattern.replaceAll('\\', '\\\\')}"]`)).toContainText('adicionado por você');
      expect(JSON.parse(readFileSync(join(app.dataDir, 'settings.json'), 'utf8')).protectedPaths).toEqual([pattern]);
      const removeButton = form.getByRole('button', { name: `Remover a proteção de ${pattern}` });
      await removeButton.click();
      const dialog = main.getByRole('dialog', { name: `Remover a proteção de ${pattern}?` });
      await dialog.getByRole('button', { name: 'Cancelar' }).click();
      await expect(dialog).toBeHidden();
      expect(JSON.parse(readFileSync(join(app.dataDir, 'settings.json'), 'utf8')).protectedPaths).toEqual([pattern]);
      await removeButton.click();
      await dialog.getByRole('button', { name: 'Remover proteção' }).click();
      await expect(form.getByRole('button', { name: `Remover a proteção de ${pattern}` })).toHaveCount(0);
      expect(JSON.parse(readFileSync(join(app.dataDir, 'settings.json'), 'utf8')).protectedPaths).toEqual([]);

      // Raiz fora da RULE-14 é recusada no campo.
      await form.getByLabel('Adicionar raiz').fill(String.raw`D:\projetos`);
      await form.getByRole('button', { name: 'Adicionar', exact: true }).click();
      await expect(form.getByLabel('Adicionar raiz')).toHaveAttribute('aria-invalid', 'true');
      await expect(form).toContainText('A raiz precisa ficar no C:.');
    } finally {
      await stopApp(app);
      rmSync(emptyRoot, { recursive: true, force: true });
    }
  });
});

// ---------------------------------------------------------------------------------------------
// Fase 2: "Analisar agora" com uma árvore de fixture como raiz extra (AC-08 a AC-13, AC-19 a AC-22).
// ---------------------------------------------------------------------------------------------

const DAY_MS = 24 * 60 * 60 * 1000;
/** Caractere que o Git Bash grava no lugar dos dois-pontos de `C:` em nomes de pasta. */
const PRIVATE_COLON = '\uF03A';

function writeFixtureFile(path: string, bytes: number | string): void {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, typeof bytes === 'string' ? bytes : Buffer.alloc(bytes, 120));
}

function ageTree(path: string, days: number): void {
  const when = new Date(Date.now() - days * DAY_MS);
  const walk = (current: string) => {
    if (statSync(current).isDirectory()) {
      for (const name of readdirSync(current)) if (name !== '.git') walk(join(current, name));
    }
    utimesSync(current, when, when);
  };
  walk(path);
}

function commitRepo(dir: string, daysAgo: number): void {
  const secs = Math.floor(Date.now() / 1000) - daysAgo * 24 * 60 * 60;
  const env = { ...process.env, GIT_AUTHOR_DATE: `${secs} +0000`, GIT_COMMITTER_DATE: `${secs} +0000` };
  const base = ['-C', dir, '-c', 'user.name=fixture', '-c', 'user.email=fixture@example.com', '-c', 'commit.gpgsign=false', '-c', 'init.defaultBranch=main'];
  for (const args of [['init', '-q'], ['add', '-A'], ['commit', '-q', '-m', 'fixture']]) {
    execFileSync('git', [...base, ...args], { env, stdio: 'ignore' });
  }
}

/** SID de "Todos": a negação vale para o usuário atual sem depender de nome (o `whoami` do Git Bash difere do Windows). */
const EVERYONE_SID = '*S-1-1-0';

interface ScanFixture {
  root: string;
  locked: string;
  /** Caminho de cada candidato esperado → regra e categoria. */
  expected: Record<string, { rule: string; category: string; checked: boolean; active?: boolean }>;
  userProtected: string;
}

/**
 * Árvore de projetos com um caso por regra de projeto do catálogo: inativo (pré-marcado), ativo,
 * protegido por regra, por conter `.git` e por caminho do usuário, pasta criada por engano,
 * casos parecidos que não são candidatos e uma pasta sem permissão de leitura.
 * Fica no C:, fora de AppData, como a RULE-14 exige de uma raiz.
 */
function buildScanFixture(): ScanFixture {
  const root = resolve('test-results', `e2e-scan-fixture-${Date.now()}`);
  const at = (relative: string) => join(root, relative);

  writeFixtureFile(at('idle/package.json'), '{}');
  writeFixtureFile(at('idle/src/index.ts'), 'export {};');
  writeFixtureFile(at('idle/node_modules/a/index.js'), 1024 * 1024);
  commitRepo(at('idle'), 40);
  ageTree(at('idle/src'), 40);
  ageTree(at('idle/package.json'), 40);

  writeFixtureFile(at('busy/package.json'), '{}');
  writeFixtureFile(at('busy/src/index.ts'), 'export {};');
  writeFixtureFile(at('busy/node_modules/b/index.js'), 512 * 1024);
  writeFixtureFile(at('busy/release-artifacts/setup-1.0.exe'), 256 * 1024);
  commitRepo(at('busy'), 0);

  writeFixtureFile(at('site/package.json'), '{}');
  writeFixtureFile(at('site/dist/index.html'), 2048);
  writeFixtureFile(at('site/dist/.git/HEAD'), 'ref: refs/heads/gh-pages');
  ageTree(at('site'), 40);

  writeFixtureFile(at('rusty/Cargo.toml'), '[package]');
  writeFixtureFile(at('rusty/src/main.rs'), 'fn main() {}');
  writeFixtureFile(at('rusty/target/CACHEDIR.TAG'), 'Signature: 8a477f597d28d172789f06886806bc55');
  writeFixtureFile(at('rusty/target/debug/app.exe'), 2 * 1024 * 1024);
  ageTree(at('rusty/src'), 40);
  ageTree(at('rusty/Cargo.toml'), 40);

  writeFixtureFile(at(`online/package.json`), '{}');
  writeFixtureFile(at(`online/C${PRIVATE_COLON}/Program Files/Git/home/x.txt`), 'x');

  writeFixtureFile(at('keep/package.json'), '{}');
  writeFixtureFile(at('keep/coverage/report.html'), 4096);

  // Parecidos que não são candidatos (AC-09).
  writeFixtureFile(at('loose/dist/bundle.js'), 100);
  writeFixtureFile(at('orphan/node_modules/x/index.js'), 100);
  writeFixtureFile(at('untagged/Cargo.toml'), '[package]');
  writeFixtureFile(at('untagged/target/debug/app.exe'), 100);

  const locked = at('locked');
  writeFixtureFile(join(locked, 'secret.txt'), 'x');
  execFileSync('icacls', [locked, '/deny', `${EVERYONE_SID}:(RD)`], { stdio: 'ignore' });

  const win = (relative: string) => at(relative).replaceAll('/', '\\');
  return {
    root,
    locked: win('locked'),
    userProtected: win('keep/coverage'),
    expected: {
      [win('idle/node_modules')]: { rule: 'node-modules', category: 'regenerable', checked: true, active: false },
      [win('busy/node_modules')]: { rule: 'node-modules', category: 'regenerable', checked: false, active: true },
      [win('rusty/target')]: { rule: 'cargo-target', category: 'regenerable', checked: true, active: false },
      [win(`online/C${PRIVATE_COLON}`)]: { rule: 'stray-path-dirs', category: 'uncertain', checked: false },
      [win('busy/release-artifacts')]: { rule: 'release-artifacts', category: 'protected', checked: false },
      [win('site/dist')]: { rule: 'build-outputs', category: 'protected', checked: false },
      [win('keep/coverage')]: { rule: 'build-outputs', category: 'protected', checked: false },
    },
  };
}

function removeScanFixture(fixture: ScanFixture): void {
  try {
    execFileSync('icacls', [fixture.locked, '/remove:d', EVERYONE_SID], { stdio: 'ignore' });
  } catch {
    // já removido
  }
  rmSync(fixture.root, { recursive: true, force: true });
}

interface RowInfo {
  path: string;
  rule: string;
  category: string;
  checked: string | null;
  disabled: string | null;
  text: string;
}

async function reviewRows(page: Page): Promise<RowInfo[]> {
  return page.locator('[data-aioson-id="review-list"] .row').evaluateAll((rows) =>
    rows.map((row) => {
      const el = row as HTMLElement;
      const box = el.querySelector('.cb');
      return {
        path: el.dataset.path ?? '',
        rule: el.dataset.rule ?? '',
        category: (el.closest('[data-category]') as HTMLElement | null)?.dataset.category ?? '',
        checked: box?.getAttribute('aria-checked') ?? null,
        disabled: box?.getAttribute('aria-disabled') ?? null,
        text: el.textContent ?? '',
      };
    }),
  );
}

function displayTitle(path: string): string {
  return path.replaceAll(PRIVATE_COLON, ':');
}

async function searchFixture(page: Page, fixture: ScanFixture): Promise<void> {
  await page.getByRole('searchbox', { name: 'Buscar por caminho ou regra' }).fill(fixture.root.split('\\').pop() ?? '');
}

test.describe('Aioson OS Monitor scan and review', () => {
  test('AC-08 AC-09 AC-10 AC-11 AC-13 AC-20 AC-21 "Analisar agora" lists exactly the fixture candidates', async () => {
    test.setTimeout(300_000);
    const fixture = buildScanFixture();
    const app = await launchApp({ ...QUIET_THRESHOLDS, scanRoots: [fixture.root], protectedPaths: [fixture.userProtected] }, {}, scanProfile(test.info().outputPath('profile')));
    try {
      const main = await app.page('/');
      await main.locator('[data-aioson-id="widget-attention"]').getByRole('button', { name: 'Analisar agora' }).click();
      await expect(main).toHaveURL(/\/review$/);
      // AC-08: estado varrendo, com progresso, e depois a lista.
      await expect(main.locator('[data-aioson-id="scan-progress"]')).toBeVisible();
      await expect(main.locator('[data-aioson-id="review-list"]')).toBeVisible({ timeout: 240_000 });
      const meta = (await main.locator('[data-aioson-id="scan-meta"]').textContent()) ?? '';
      test.info().annotations.push({ type: 'scan', description: meta });

      await searchFixture(main, fixture);
      const rows = await reviewRows(main);
      expect(rows.map((r) => r.path).sort()).toEqual(Object.keys(fixture.expected).sort());
      for (const row of rows) {
        const expected = fixture.expected[row.path];
        expect(row.rule, row.path).toBe(expected.rule);
        expect(row.category, row.path).toBe(expected.category);
        if (expected.category === 'protected') {
          expect(row.disabled, row.path).toBe('true');
        } else {
          expect(row.checked, row.path).toBe(String(expected.checked));
        }
        if (expected.active !== undefined) expect(row.text.includes('projeto ativo'), row.path).toBe(expected.active);
      }
      const byPath = (suffix: string) => rows.find((r) => r.path.endsWith(suffix))!;
      expect(byPath('site\\dist').text).toContain('Contém .git: repositório git.');
      expect(byPath('keep\\coverage').text).toContain('Está nos seus caminhos protegidos');
      expect(byPath(`online\\C${PRIVATE_COLON}`).text).toContain('criada por engano');

      // AC-13: a pasta sem permissão aparece como não lida e a varredura seguiu.
      await expect(main.locator('[data-aioson-id="scan-unread"]')).toContainText(fixture.locked);
      await expect(main.locator('[data-aioson-id="scan-unread"]')).toContainText('sem permissão de leitura');

      // AC-20: filtro Protegido e busca sem resultado.
      await main.getByRole('group', { name: 'Filtrar por categoria' }).getByRole('button', { name: /^Protegido/ }).click();
      expect((await reviewRows(main)).map((r) => r.category)).toEqual(['protected', 'protected', 'protected']);
      await main.getByRole('group', { name: 'Filtrar por categoria' }).getByRole('button', { name: /^Tudo/ }).click();
      await main.getByRole('searchbox', { name: 'Buscar por caminho ou regra' }).fill('nada-com-esse-nome-123');
      await expect(main.locator('[data-aioson-id="review-list"]')).toContainText('Nenhum item com esse filtro.');
      await searchFixture(main, fixture);

      // AC-21: marcar um item ativo à mão soma no total; desmarcar tudo e voltar aos recomendados.
      const total = main.locator('[data-aioson-id="selection-total"]');
      const countOf = async () => Number(((await total.textContent()) ?? '').split(' ')[0]);
      const before = await countOf();
      const busyBox = main.getByRole('checkbox', { name: `Marcar ${displayTitle(byPath('busy\\node_modules').path)}` });
      await busyBox.click();
      await expect(busyBox).toHaveAttribute('aria-checked', 'true');
      expect(await countOf()).toBe(before + 1);
      await main.getByRole('button', { name: 'Desmarcar tudo' }).first().click();
      await expect(total).toHaveText('0 itens · 0 MB');
      await main.getByRole('button', { name: 'Selecionar recomendados' }).first().click();
      expect(await countOf()).toBe(before);
      await expect(busyBox).toHaveAttribute('aria-checked', 'false');
      // AC-SR-26: only the two marked regenerable projects (1 + 2 MB) count toward the projection.
      const projection = main.locator('[data-aioson-id="ruler-projection"]');
      await expect(projection).toContainText('+3 MB estimados');
      await main.getByRole('checkbox', { name: `Marcar ${displayTitle(byPath(`online\\C${PRIVATE_COLON}`).path)}` }).click();
      expect(await countOf()).toBe(before + 1);
      await expect(projection).toContainText('+3 MB estimados');
      for (const suffix of ['idle\\node_modules', 'rusty\\target']) {
        await main.getByRole('checkbox', { name: 'Marcar ' + byPath(suffix).path }).click();
      }
      expect(await countOf()).toBe(1);
      await expect(projection).toContainText('sem remoção direta');
    } finally {
      await stopApp(app);
      removeScanFixture(fixture);
    }
  });

  test('AC-19 AC-22 AC-06 AC-07 detail shows the rule text, "Ignorar" and "Ignorar sempre" undo, Painel sources filter the review', async () => {
    test.setTimeout(300_000);
    const fixture = buildScanFixture();
    const app = await launchApp({ ...QUIET_THRESHOLDS, scanRoots: [fixture.root] }, {}, scanProfile(test.info().outputPath('profile')));
    try {
      const main = await app.page('/');
      await main.locator('[data-aioson-id="topbar"]').getByRole('button', { name: 'Analisar agora' }).click();
      await expect(main.locator('[data-aioson-id="review-list"]')).toBeVisible({ timeout: 240_000 });
      await searchFixture(main, fixture);
      const idle = join(fixture.root, 'idle', 'node_modules');
      const rusty = join(fixture.root, 'rusty', 'target');

      // AC-19: sem IA, o detalhe mostra o texto fixo da regra, o custo, o destino e o projeto.
      await main.getByRole('button', { name: `Ver detalhe de ${idle}` }).click();
      const detail = main.locator('[data-aioson-id="item-detail"]');
      await expect(detail).toContainText('Explicação (texto fixo da regra)');
      await expect(detail).toContainText('node_modules com package.json no pai');
      await expect(detail).toContainText('Custo de regenerar');
      await expect(detail).toContainText('Apagado de vez. Libera o C: na hora.');
      await expect(detail).toContainText('idle · último commit há 40 dias');

      // AC-22: "Ignorar" tira o item desta análise, com "Desfazer".
      await main.getByRole('button', { name: `Ver detalhe de ${rusty}` }).click();
      await detail.getByRole('button', { name: 'Ignorar nesta varredura' }).click();
      await expect(main.getByRole('button', { name: `Ver detalhe de ${rusty}` })).toHaveCount(0);
      await main.getByRole('button', { name: 'Desfazer' }).click();
      await expect(main.getByRole('button', { name: `Ver detalhe de ${rusty}` })).toHaveCount(1);
      await expect(main.getByRole('checkbox', { name: `Marcar ${rusty}` })).toHaveAttribute('aria-checked', 'true');

      // AC-22: "Ignorar sempre" vira caminho protegido (gravado nas configurações), com "Desfazer".
      await main.getByRole('button', { name: `Ver detalhe de ${idle}` }).click();
      await detail.getByRole('button', { name: 'Ignorar sempre' }).click();
      await expect(main.getByRole('checkbox', { name: `Marcar ${idle}` })).toHaveCount(0);
      await expect(detail).toContainText('Está nos seus caminhos protegidos');
      const saved = () => JSON.parse(readFileSync(join(app.dataDir, 'settings.json'), 'utf8')) as { protectedPaths: string[] };
      expect(saved().protectedPaths).toContain(idle);
      await main.getByRole('button', { name: 'Desfazer' }).click();
      await expect(main.getByRole('checkbox', { name: `Marcar ${idle}` })).toHaveAttribute('aria-checked', 'true');
      expect(saved().protectedPaths).not.toContain(idle);

      // AC-06 AC-07: o Painel mostra a lista pronta e as maiores fontes; uma fonte abre a Revisão filtrada.
      await navLink(main, 'Painel').click();
      await expect(main.locator('[data-aioson-id="widget-attention"]')).toHaveAttribute('data-state', 'ready');
      await expect(main.locator('[data-aioson-id="widget-attention"]')).toContainText('Lista pronta:');
      await expect(main.locator('[data-aioson-id="widget-sources"]')).toHaveAttribute('data-state', 'ready');
      const source = main.locator('[data-aioson-id^="source-"]:not([data-aioson-id="source-docker"])').first();
      const sourceKey = ((await source.getAttribute('data-aioson-id')) ?? '').replace('source-', '');
      const sourceLabel = ((await source.locator('.lbl').textContent()) ?? '').trim();
      await source.click();
      await expect(main).toHaveURL(/\/review$/);
      await expect(main.locator('[data-aioson-id="source-filter"]')).toContainText(`Filtrado por fonte: ${sourceLabel}`);
      const rulesOfSource = sourceKey === 'ai-sessions' ? ['claude-transcripts', 'codex-sessions'] : [sourceKey];
      const shownRules = [...new Set((await reviewRows(main)).map((r) => r.rule))];
      expect(shownRules.length).toBeGreaterThan(0);
      expect(shownRules.every((rule) => rulesOfSource.includes(rule)), JSON.stringify(shownRules)).toBe(true);
    } finally {
      await stopApp(app);
      removeScanFixture(fixture);
    }
  });

  test('AC-08 "Analisar agora" in the tray popover scans and opens the review in the main window', async () => {
    test.setTimeout(300_000);
    const fixture = buildScanFixture();
    const app = await launchApp({ ...QUIET_THRESHOLDS, scanRoots: [fixture.root] }, {}, scanProfile(test.info().outputPath('profile')));
    try {
      const main = await app.page('/');
      const tray = await app.page('/tray');
      await tray.locator('[data-aioson-id="tray-popover"]').getByRole('button', { name: 'Analisar agora' }).click();
      await expect(main).toHaveURL(/\/review$/);
      await expect(main.locator('[data-aioson-id="review-list"]')).toBeVisible({ timeout: 240_000 });
      // O popover continua na própria rota (não vira a janela do app).
      await expect(tray).toHaveURL(/\/tray$/);
      await expect(tray.locator('[data-aioson-id="tray-summary"]')).toContainText('Lista pronta:');
    } finally {
      await stopApp(app);
      removeScanFixture(fixture);
    }
  });

  // Smoke do critério de pronto no C:\dev real (opt-in: AIOSON_OS_MONITOR_E2E_REAL_SCAN=1).
  test('real C:\\dev scan lists aioson-play target as active and unchecked and release-artifacts only as protected', async () => {
    test.skip(process.env.AIOSON_OS_MONITOR_E2E_REAL_SCAN !== '1', 'set AIOSON_OS_MONITOR_E2E_REAL_SCAN=1 to scan the real C:\\dev');
    test.setTimeout(900_000);
    const app = await launchApp();
    try {
      const main = await app.page('/');
      await main.locator('[data-aioson-id="widget-attention"]').getByRole('button', { name: 'Analisar agora' }).click();
      await expect(main.locator('[data-aioson-id="review-list"]')).toBeVisible({ timeout: 840_000 });
      const meta = (await main.locator('[data-aioson-id="scan-meta"]').textContent()) ?? '';
      console.log(`real scan: ${meta}`);
      test.info().annotations.push({ type: 'real-scan', description: meta });
      await main.getByRole('searchbox', { name: 'Buscar por caminho ou regra' }).fill('aioson-play\\');
      const rows = await reviewRows(main);
      const target = rows.find((r) => r.path.toLowerCase() === 'c:\\dev\\aioson-play\\src-tauri\\target');
      expect(target, JSON.stringify(rows.map((r) => r.path))).toBeDefined();
      expect(target!.text).toContain('projeto ativo');
      expect(target!.checked).toBe('false');
      const releases = rows.filter((r) => r.rule === 'release-artifacts');
      expect(releases.length).toBeGreaterThan(0);
      for (const release of releases) {
        expect(release.category).toBe('protected');
        expect(release.disabled).toBe('true');
      }
    } finally {
      await stopApp(app);
    }
  });
});

// ---------------------------------------------------------------------------------------------
// Fase 3: lote confirmado no modal, execução, Histórico e retomada (AC-23 a AC-33, AC-56).
// ---------------------------------------------------------------------------------------------

/** Linhas do Histórico/auditoria gravadas pelo app na pasta de dados. */
function readJsonLines(path: string): Array<Record<string, unknown>> {
  return readFileSync(path, 'utf8')
    .trim()
    .split('\n')
    .filter(Boolean)
    .map((line) => JSON.parse(line) as Record<string, unknown>);
}

async function batchStatuses(page: Page): Promise<Record<string, { status: string; text: string }>> {
  return page.locator('[data-aioson-id="batch-items"] li').evaluateAll((items) =>
    Object.fromEntries(
      items.map((li) => {
        const el = li as HTMLElement;
        return [el.dataset.path ?? '', { status: el.dataset.status ?? '', text: el.textContent ?? '' }];
      }),
    ),
  );
}

/** Pasta num drive que não existe nesta máquina (o D: desconectado). */
function missingDriveDir(): string {
  const letter = 'ZYXWVUTSRQPONMLKJIHGF'.split('').find((l) => !existsSync(`${l}:\\`));
  if (!letter) throw new Error('every drive letter is in use');
  return `${letter}:\\CleanDev\\quarantine`;
}

/** Destino temporário da quarentena: no D: quando ele existe (como no app real), senão em test-results. */
function tempQuarantineDir(name: string): string {
  const base = existsSync('D:\\') ? 'D:\\CleanDev' : resolve('test-results');
  return join(base, `e2e-${name}-${Date.now()}`);
}

function formatDate(atMs: number): string {
  return new Date(atMs).toLocaleDateString('pt-BR');
}

test.describe('Aioson OS Monitor confirmed batch', () => {
  test('AC-23 AC-24 AC-25 AC-26 AC-29 AC-33 AC-56 confirming a batch deletes the fixture folders, cancelling changes nothing, history keeps it', async () => {
    test.setTimeout(420_000);
    const fixture = buildScanFixture();
    const offline = missingDriveDir();
    const offlineDrive = offline.slice(0, 2);
    const app = await launchApp({ ...QUIET_THRESHOLDS, scanRoots: [fixture.root], quarantineDir: offline }, {}, scanProfile(test.info().outputPath('profile')));
    const at = (relative: string) => join(fixture.root, relative);
    const idle = at('idle\\node_modules');
    const busy = at('busy\\node_modules');
    const rusty = at('rusty\\target');
    const stray = at(`online\\C${PRIVATE_COLON}`);
    try {
      const main = await app.page('/');
      await main.locator('[data-aioson-id="widget-attention"]').getByRole('button', { name: 'Analisar agora' }).click();
      await expect(main.locator('[data-aioson-id="review-list"]')).toBeVisible({ timeout: 240_000 });
      // Só itens da fixture: nada do catálogo real desta máquina entra nos lotes.
      await main.getByRole('button', { name: 'Desmarcar tudo' }).first().click();
      await searchFixture(main, fixture);
      await main.getByRole('checkbox', { name: `Marcar ${idle}` }).click();
      await main.getByRole('checkbox', { name: `Marcar ${busy}` }).click();
      await expect(main.locator('[data-aioson-id="selection-total"]')).toHaveText(/^2 itens · /);

      // AC-23 AC-56: o modal mostra o que sai de vez; Esc e "Cancelar" fecham sem mudar nada no disco.
      const confirm = main.locator('[data-aioson-id="action-review-confirm"]');
      await confirm.click();
      const modal = main.getByRole('dialog');
      await expect(modal).toHaveAccessibleName(/^Limpar 2 itens \(.+\) do C:\?$/);
      await expect(modal).toContainText('Não dá para desfazer.');
      await expect(modal.getByRole('button', { name: 'Cancelar' })).toBeFocused();
      const lines = await modal.locator('[data-aioson-id="summary-items"] li').allTextContents();
      expect(lines.sort()).toEqual([`apagar · ${busy}`, `apagar · ${idle}`].sort());
      await main.keyboard.press('Escape');
      await expect(main.getByRole('dialog')).toHaveCount(0);
      await confirm.click();
      await main.getByRole('dialog').getByRole('button', { name: 'Cancelar' }).click();
      await expect(main.getByRole('dialog')).toHaveCount(0);
      expect(existsSync(idle) && existsSync(busy)).toBe(true);
      expect(existsSync(join(app.dataDir, 'history.jsonl'))).toBe(false);

      // AC-24 AC-25: "Limpar X" executa só o lote mostrado e termina com o espaço medido.
      await confirm.click();
      await main.getByRole('dialog').getByRole('button', { name: /^Limpar / }).click();
      await expect(main).toHaveURL(/\/batch$/);
      const result = main.locator('[data-aioson-id="batch-result"]');
      await expect(result).toBeVisible({ timeout: 60_000 });
      await expect(result).toContainText('Variação do espaço livre no C:');
      await expect(result).toContainText('concluída');
      const first = await batchStatuses(main);
      expect(Object.keys(first).sort()).toEqual([busy, idle].sort());
      expect(Object.values(first).map((i) => i.status)).toEqual(['done', 'done']);
      expect(existsSync(idle)).toBe(false);
      expect(existsSync(busy)).toBe(false);
      for (const kept of ['idle\\package.json', 'busy\\package.json', 'busy\\release-artifacts', 'site\\dist', 'keep\\coverage', 'rusty\\target']) {
        expect(existsSync(at(kept)), kept).toBe(true);
      }

      // AC-26: uma pasta que mudou depois da varredura é pulada com o motivo; AC-29 (RULE-06): com o
      // drive da quarentena ausente, o incerto é pulado com o motivo. Nada disso sai do disco.
      writeFixtureFile(at('rusty\\target\\debug\\new.o'), 64);
      await navLink(main, 'Revisão').click();
      await expect(main.getByRole('checkbox', { name: `Marcar ${idle}` })).toHaveCount(0);
      await main.getByRole('button', { name: 'Desmarcar tudo' }).first().click();
      await main.getByRole('checkbox', { name: `Marcar ${rusty}` }).click();
      await main.getByRole('checkbox', { name: `Marcar ${displayTitle(stray)}` }).click();
      await confirm.click();
      await expect(main.getByRole('dialog')).toContainText('A quarentena não pode receber os incertos agora');
      await expect(main.getByRole('dialog')).toContainText(`O ${offlineDrive} não está disponível. 1 item incerto será pulado, não apagado.`);
      await main.getByRole('dialog').getByRole('button', { name: /^Limpar / }).click();
      await expect(main.locator('[data-aioson-id="batch-partial"]')).toBeVisible({ timeout: 60_000 });
      const second = await batchStatuses(main);
      expect(second[rusty].status).toBe('skipped');
      expect(second[rusty].text).toContain('pulado: mudou desde a varredura');
      expect(second[stray].status).toBe('skipped');
      expect(second[stray].text).toContain(`pulado: o ${offlineDrive} não está disponível`);
      expect(existsSync(at('rusty\\target\\debug\\app.exe')) && existsSync(stray)).toBe(true);

      // AC-33: o Histórico mostra os dois lotes; o detalhe tem o resultado e a regra de cada item.
      await navLink(main, 'Histórico').click();
      const rows = main.locator('[data-aioson-id="history-table"] tbody tr.clickable');
      await expect(rows).toHaveCount(2);
      await expect(rows.nth(1)).toContainText('análise pedida por você · confirmada por você');
      await expect(rows.nth(1)).toContainText('2 (2 apagados, 0 quarentena)');
      await rows.nth(1).getByRole('button').click();
      const detail = main.locator('[data-aioson-id^="hist-items-"]');
      await expect(detail).toContainText(idle);
      await expect(detail.locator('li')).toHaveText([/apagado · node-modules/, /apagado · node-modules/]);
      const history = readJsonLines(join(app.dataDir, 'history.jsonl'));
      expect(history).toHaveLength(2);
      expect((history[0].items as Array<{ path: string }>).map((i) => i.path).sort()).toEqual([busy, idle].sort());
      const audit = readJsonLines(join(app.dataDir, 'audit.jsonl')).map((line) => line.kind);
      expect(audit).toContain('reading');
      expect(audit.filter((kind) => kind === 'batch-finished')).toHaveLength(2);

      // Painel: "Última limpeza" vem do Histórico.
      await navLink(main, 'Painel').click();
      await expect(main.locator('[data-aioson-id="widget-last-cleanup"]')).toHaveAttribute('data-state', 'ready');
      await expect(main.locator('[data-aioson-id="widget-last-cleanup"]')).toContainText('2 itens · 2 pulados');
    } finally {
      await stopApp(app);
      removeScanFixture(fixture);
    }
  });

  test('AC-26 AC-30 an item skipped or failed with a long path in the reason keeps its own path readable', async () => {
    test.setTimeout(300_000);
    const fixture = buildScanFixture();
    const idle = join(fixture.root, 'idle\\node_modules');
    // Arquivo fundo preso por outro processo sem compartilhar: apagar falha com "arquivo em uso: <caminho>".
    const held = join(idle, 'a', 'cache', 'No_Vary_Search', 'journal-with-a-long-enough-name.baj');
    writeFixtureFile(held, 'x');
    // O caminho vai pelo ambiente: na linha de comando, a conferência do lote veria o item em uso e o pularia.
    const holder = spawn(
      'powershell.exe',
      ['-NoProfile', '-Command', "$f = [IO.File]::Open($env:HELD_FILE, 'Open', 'Read', 'None'); 'held'; [Console]::In.ReadLine() | Out-Null; $f.Close()"],
      { env: { ...process.env, HELD_FILE: held }, stdio: ['pipe', 'pipe', 'ignore'], windowsHide: true },
    );
    let app: RunningApp | undefined;
    try {
      await new Promise<void>((ok, fail) => {
        holder.stdout!.on('data', (chunk) => String(chunk).includes('held') && ok());
        holder.on('exit', (code) => fail(new Error(`the file holder exited with ${code}`)));
      });
      app = await launchApp({ scanRoots: [fixture.root], warningGb: 2, criticalGb: 1 }, {}, scanProfile(test.info().outputPath('profile')));
      const main = await app.page('/');
      await main.locator('[data-aioson-id="widget-attention"]').getByRole('button', { name: 'Analisar agora' }).click();
      await expect(main.locator('[data-aioson-id="review-list"]')).toBeVisible({ timeout: 240_000 });
      await main.getByRole('button', { name: 'Desmarcar tudo' }).first().click();
      await searchFixture(main, fixture);
      await main.getByRole('checkbox', { name: `Marcar ${idle}` }).click();
      await main.locator('[data-aioson-id="action-review-confirm"]').click();
      await main.getByRole('dialog').getByRole('button', { name: /^Limpar / }).click();
      await expect(main.locator('[data-aioson-id="batch-partial"]')).toBeVisible({ timeout: 60_000 });

      // A conferência acha o arquivo preso e pula o item; se ele prender no meio, o item falha. Os dois trazem o caminho.
      const statuses = await batchStatuses(main);
      expect(['skipped', 'failed'], JSON.stringify(statuses)).toContain(statuses[idle]?.status);
      const item = main.locator('[data-aioson-id="batch-items"] li').filter({ hasText: 'arquivo em uso: ' });
      await expect(item.locator('.st')).toContainText(`arquivo em uso: ${held}`);
      // O motivo quebra a linha na própria coluna; o caminho do item não fica espremido em uma letra por linha.
      const box = await item.evaluate((li) => {
        const width = (selector: string) => (li.querySelector(selector) as HTMLElement).getBoundingClientRect().width;
        return { row: li.getBoundingClientRect().width, path: width('.p'), reason: width('.st') };
      });
      expect(box.path, JSON.stringify(box)).toBeGreaterThanOrEqual(box.reason);
      expect(box.path, JSON.stringify(box)).toBeGreaterThan(box.row * 0.4);
      await main.screenshot({ path: test.info().outputPath('long-reason.png') });
    } finally {
      holder.stdin!.end();
      holder.kill();
      if (app) await stopApp(app);
      removeScanFixture(fixture);
    }
  });

  test('AC-32 reopening after an interrupted batch shows it, finishes the item in progress and leaves the rest', async () => {
    const root = resolve('test-results', `e2e-recover-${Date.now()}`);
    const started = join(root, 'started\\node_modules');
    const waiting = join(root, 'waiting\\node_modules');
    writeFixtureFile(join(started, 'left.js'), 1024);
    writeFixtureFile(join(waiting, 'keep.js'), 1024);
    for (const dir of [started, waiting]) {
      writeFileSync(join(dirname(dir), 'package.json'), '{}');
      const old = new Date(Date.now() - 180_000);
      utimesSync(join(dir, dir === started ? 'left.js' : 'keep.js'), old, old);
    }
    const now = Date.now();
    const item = (id: string, path: string) => ({
      candidateId: id,
      rule: 'node-modules',
      category: 'regenerable',
      action: 'delete',
      path,
      label: null,
      entries: [path],
      estimatedBytes: 1024,
      via: null,
      commandLine: null,
      projectRoot: null,
      wasActive: false,
    });
    // Python exposes the full Windows volume serial and 128-bit file ID without JS rounding.
    const header = execFileSync('python', ['-B', '-c', `
import json, os, sys
batch = json.load(sys.stdin)
for item in batch['items']:
    stat = os.stat(item['path'])
    item['entryStamps'] = [[stat.st_dev, stat.st_ino & ((1 << 64) - 1), stat.st_ino >> 64,
                            stat.st_mtime_ns // 100 + 116444736000000000, stat.st_size]]
print(json.dumps(batch))
`], { input: JSON.stringify({ type: 'batch', id: 'e2e-interrupted', trigger: 'manual', confirmedAtMs: now - 60_000, scanStartedAtMs: now - 120_000, activeProjectDays: 14, freeBeforeBytes: null, items: [item('a', started), item('b', waiting)] }), encoding: 'utf8' }).trim();
    const journal = [
      header,
      { type: 'step', index: 0, step: 'revalidating', atMs: now - 50_000 },
      { type: 'step', index: 0, step: 'deleting', atMs: now - 40_000 },
    ]
      .map((line) => typeof line === 'string' ? line : JSON.stringify(line))
      .join('\n');
    const app = await launchApp(undefined, { 'batch-journal.jsonl': `${journal}\n` });
    try {
      const main = await app.page('/batch');
      const banner = main.locator('[data-aioson-id="batch-recovered"]');
      await expect(banner).toContainText('A limpeza anterior foi interrompida às');
      await expect(banner).toContainText('O restante dele foi apagado agora.');
      await expect(main.locator('[data-aioson-id="batch-result"]')).toContainText('interrompida');
      const statuses = await batchStatuses(main);
      expect(statuses[started].status).toBe('done');
      expect(statuses[waiting].status).toBe('notProcessed');
      expect(statuses[waiting].text).toContain('não processado: o app fechou antes deste item');
      expect(existsSync(started)).toBe(false);
      expect(existsSync(join(waiting, 'keep.js'))).toBe(true);
      expect(existsSync(join(app.dataDir, 'batch-journal.jsonl'))).toBe(false);
      const history = readJsonLines(join(app.dataDir, 'history.jsonl'));
      expect(history.map((batch) => [batch.id, batch.status])).toEqual([['e2e-interrupted', 'interrupted']]);
    } finally {
      await stopApp(app);
      rmSync(root, { recursive: true, force: true });
    }
  });
});

// Fase 4: quarentena num destino temporário no D: (AC-25, AC-28, AC-34 a AC-37, AC-56).
test.describe('Aioson OS Monitor quarantine', () => {
  /** Analisa, marca só o incerto da fixture e confirma o lote; devolve o modal visto antes de confirmar. */
  async function quarantineStray(main: Page, fixture: ScanFixture, stray: string, dest: string): Promise<void> {
    await main.locator('[data-aioson-id="topbar"]').getByRole('button', { name: 'Analisar agora' }).click();
    const newList = main.getByRole('button', { name: 'Ver a nova lista' });
    const strayBox = main.getByRole('checkbox', { name: `Marcar ${displayTitle(stray)}` });
    // AC-54: com seleção em uso, a lista nova espera em "Nova lista pronta".
    await expect(newList.or(strayBox)).toBeVisible({ timeout: 240_000 });
    if (await newList.isVisible()) await newList.click();
    await main.getByRole('button', { name: 'Desmarcar tudo' }).first().click();
    await searchFixture(main, fixture);
    await strayBox.click();
    await main.locator('[data-aioson-id="action-review-confirm"]').click();
    const modal = main.getByRole('dialog');
    // AC-23: destino, "Restaurável por 7 dias" e a data de saída, sem aviso de destino indisponível.
    await expect(modal.locator('[data-aioson-id="summary-quarantine"]')).toContainText(
      `Mover para a quarentena em ${dest}: 1 item. Restaurável por 7 dias, até ${formatDate(Date.now() + 7 * DAY_MS)}; depois sai do D: de vez, sem novo pedido.`,
    );
    await expect(modal.locator('[data-aioson-id="summary-quarantine-note"]')).toHaveCount(0);
    await modal.getByRole('button', { name: /^Limpar / }).click();
    await expect(main.locator('[data-aioson-id="batch-result"]')).toBeVisible({ timeout: 120_000 });
  }

  test('AC-25 AC-28 AC-34 AC-35 AC-36 AC-56 an uncertain item leaves C: for the quarantine, "Restaurar" brings it back and "Apagar agora" removes it', async () => {
    test.setTimeout(600_000);
    test.skip(!existsSync('D:\\'), 'the quarantine smoke needs a D: drive');
    const fixture = buildScanFixture();
    const dest = tempQuarantineDir('flow');
    const app = await launchApp({ ...QUIET_THRESHOLDS, scanRoots: [fixture.root], quarantineDir: dest }, {}, scanProfile(test.info().outputPath('profile')));
    const stray = join(fixture.root, `online\\C${PRIVATE_COLON}`);
    const strayFile = join(stray, 'Program Files\\Git\\home\\x.txt');
    const batchDirs = () => (existsSync(dest) ? readdirSync(dest) : []);
    try {
      const main = await app.page('/');

      // AC-28 AC-25: copiado, conferido e só então apagado do C:; o resultado mostra o total enviado.
      await quarantineStray(main, fixture, stray, dest);
      const moved = await batchStatuses(main);
      expect(moved[stray].status).toBe('done');
      expect(moved[stray].text).toContain('na quarentena');
      await expect(main.locator('[data-aioson-id="batch-quarantined"]')).toContainText('enviados à quarentena');
      expect(existsSync(stray)).toBe(false);
      expect(batchDirs()).toHaveLength(1);
      expect(existsSync(join(dest, batchDirs()[0], 'manifest.json'))).toBe(true);

      // Painel: o widget conta o item e quando ele expira.
      await navLink(main, 'Painel').click();
      const widget = main.locator('[data-aioson-id="widget-quarantine"]');
      await expect(widget).toHaveAttribute('data-state', 'ready');
      await expect(widget).toContainText('1 item');
      await expect(widget).toContainText('O próximo expira em 7 dias.');

      // AC-34: caminho original, tamanho, entrada, expiração fixada e a autorização dada no lote.
      await navLink(main, 'Quarentena').click();
      const row = main.locator('[data-aioson-id="quarantine-table"] tbody tr');
      await expect(row).toHaveCount(1);
      await expect(row).toContainText(displayTitle(stray));
      await expect(row).toContainText('em 7 dias');
      await expect(row).toContainText(formatDate(Date.now()));
      await expect(row).toContainText(formatDate(Date.now() + 7 * DAY_MS));
      await expect(main.locator('#view')).toContainText('essa saída foi autorizada quando você confirmou o lote');

      // AC-35 AC-56: "Restaurar" abre o modal; Esc não faz nada; confirmado, o item volta ao C:.
      await row.getByRole('button', { name: 'Restaurar' }).click();
      const restoreModal = main.getByRole('dialog');
      await expect(restoreModal).toHaveAccessibleName('Restaurar C: para o C:?');
      await expect(restoreModal).toContainText('Se já existir algo nesse caminho, nada é sobrescrito.');
      await main.keyboard.press('Escape');
      await expect(main.getByRole('dialog')).toHaveCount(0);
      expect(existsSync(stray)).toBe(false);
      await row.getByRole('button', { name: 'Restaurar' }).click();
      await main.getByRole('dialog').getByRole('button', { name: /^Restaurar \d/ }).click();
      await expect(main.locator('[data-aioson-id="toast-action"]').filter({ hasText: 'Restaurado para o caminho original.' })).toBeVisible();
      await expect(main.locator('[data-aioson-id="quarantine-empty"]')).toBeVisible();
      expect(readFileSync(strayFile, 'utf8')).toBe('x');
      expect(batchDirs()).toHaveLength(0);

      // AC-36 AC-56: de novo na quarentena; "Apagar agora" é destrutivo, "Cancelar" não faz nada, confirmado sai do D:.
      await quarantineStray(main, fixture, stray, dest);
      expect(existsSync(stray)).toBe(false);
      await navLink(main, 'Quarentena').click();
      await row.getByRole('button', { name: 'Apagar agora' }).click();
      const purgeModal = main.getByRole('dialog');
      await expect(purgeModal).toHaveAccessibleName('Apagar C: de vez?');
      await expect(purgeModal).toContainText('Não dá para desfazer.');
      await purgeModal.getByRole('button', { name: 'Cancelar' }).click();
      await expect(row).toHaveCount(1);
      await row.getByRole('button', { name: 'Apagar agora' }).click();
      await main.getByRole('dialog').getByRole('button', { name: /^Apagar \d/ }).click();
      await expect(main.locator('[data-aioson-id="quarantine-empty"]')).toBeVisible();
      expect(batchDirs()).toHaveLength(0);
      expect(existsSync(stray)).toBe(false);

      // Histórico: os dois lotes e as duas saídas da quarentena.
      await navLink(main, 'Histórico').click();
      await expect(main.locator('[data-aioson-id="history-table"] tbody tr.clickable').first()).toContainText('1 (0 apagados, 1 quarentena)');
      const log = main.locator('[data-aioson-id="quarantine-log"] tbody tr');
      await expect(log).toHaveCount(2);
      await expect(log.nth(0)).toContainText('apagado agora');
      await expect(log.nth(1)).toContainText('restaurado');
    } finally {
      await stopApp(app);
      removeScanFixture(fixture);
      rmSync(dest, { recursive: true, force: true });
    }
  });

  // O desinstalador NSIS do Tauri (instalação por usuário) só apaga `%APPDATA%\<identificador>` com
  // /DELETEAPPDATA; a quarentena fica no D:. Instalar e desinstalar de verdade é o smoke manual.
  test('AC-48 reopening with the data folder the uninstaller keeps resumes the quarantine and the history', async () => {
    const conf = JSON.parse(readFileSync(resolve('src-tauri/tauri.conf.json'), 'utf8'));
    expect(conf.identifier).toBe('com.cleandev.app');
    expect(conf.bundle.targets).toContain('nsis');
    expect(conf.bundle.windows.nsis.installMode).toBe('currentUser');
    test.setTimeout(300_000);
    test.skip(!existsSync('D:\\'), 'the quarantine smoke needs a D: drive');

    const fixture = buildScanFixture();
    const dest = tempQuarantineDir('reinstall');
    const first = await launchApp({ ...QUIET_THRESHOLDS, scanRoots: [fixture.root], quarantineDir: dest }, {}, scanProfile(test.info().outputPath('profile')));
    const stray = join(fixture.root, `online\\C${PRIVATE_COLON}`);
    let again: Awaited<ReturnType<typeof launchApp>> | null = null;
    try {
      await quarantineStray(await first.page('/'), fixture, stray, dest);
      expect(existsSync(stray)).toBe(false);
      // Fechado à força, como o desinstalador encerra o app; a pasta de dados fica.
      await killApp(first);

      again = await launchApp(undefined, {}, {}, first.dataDir);
      const main = await again.page('/');
      await navLink(main, 'Quarentena').click();
      const row = main.locator('[data-aioson-id="quarantine-table"] tbody tr');
      await expect(row).toHaveCount(1);
      await expect(row).toContainText(displayTitle(stray));
      await expect(row).toContainText('em 7 dias');
      await navLink(main, 'Histórico').click();
      const batches = main.locator('[data-aioson-id="history-table"] tbody tr.clickable');
      await expect(batches).toHaveCount(1);
      await expect(batches.first()).toContainText('1 (0 apagados, 1 quarentena)');
    } finally {
      if (again) await stopApp(again);
      else await stopApp(first);
      removeScanFixture(fixture);
      rmSync(dest, { recursive: true, force: true });
    }
  });

  test('AC-36 AC-37 on start, items past the fixed date leave the destination, the rest stay listed and a missing drive pauses them', async () => {
    const dest = tempQuarantineDir('expiry');
    const offline = missingDriveDir();
    const now = Date.now();
    const record = (index: number, root: string, name: string, expiresAtMs: number) => {
      const dir = join(root, 'e2e-batch', String(index));
      const original = join(resolve('test-results'), 'gone', name);
      return {
        id: `e2e-batch-${index}`,
        batchId: 'e2e-batch',
        rule: 'codex-sessions',
        path: original,
        label: null,
        root,
        dir,
        entries: [{ original, stored: join(dir, '0', name) }],
        sizeBytes: 3,
        movedAtMs: now - 8 * DAY_MS,
        expiresAtMs,
        state: 'active',
        note: null,
        conflicts: [],
      };
    };
    const expired = record(0, dest, 'expired.jsonl', now - DAY_MS);
    const kept = record(1, dest, 'kept.jsonl', now + 3 * DAY_MS);
    const paused = record(2, offline, 'paused.jsonl', now - DAY_MS);
    writeFixtureFile(expired.entries[0].stored, 'old');
    writeFixtureFile(kept.entries[0].stored, 'new');
    const index = JSON.stringify({ version: 1, records: [expired, kept, paused] });
    const app = await launchApp({ quarantineDir: dest }, { 'quarantine-index.json': index });
    try {
      const main = await app.page('/');
      // AC-36: vencido com o app fechado, sai do destino na abertura; o que não venceu fica.
      await expect.poll(() => existsSync(expired.dir), { timeout: 20_000 }).toBe(false);
      expect(existsSync(kept.entries[0].stored)).toBe(true);

      await navLink(main, 'Quarentena').click();
      const rows = main.locator('[data-aioson-id="quarantine-table"] tbody tr');
      await expect(rows).toHaveCount(2);
      const keptRow = rows.filter({ hasText: 'kept.jsonl' });
      const pausedRow = rows.filter({ hasText: 'paused.jsonl' });
      await expect(keptRow).toContainText('em 3 dias');
      await expect(keptRow.getByRole('button', { name: 'Restaurar' })).toBeEnabled();

      // AC-37: o drive do item ausente pausa restaurar, apagar e expirar, com o aviso na tela.
      const banner = main.locator('[data-aioson-id="d-unavailable"]');
      await expect(banner).toContainText(`O ${offline.slice(0, 2)} não está acessível`);
      await expect(banner).toContainText('Restaurar e expirar ficam pausados');
      await expect(pausedRow.getByRole('button', { name: 'Restaurar' })).toBeDisabled();
      await expect(pausedRow.getByRole('button', { name: 'Apagar agora' })).toBeDisabled();

      // O Histórico registra a expiração com a data fixada no lote.
      await navLink(main, 'Histórico').click();
      const log = main.locator('[data-aioson-id="quarantine-log"] tbody tr');
      await expect(log).toHaveCount(1);
      await expect(log).toContainText('expirou');
      await expect(log).toContainText('expired.jsonl');
      const events = readJsonLines(join(app.dataDir, 'quarantine-log.jsonl'));
      expect(events.map((event) => [event.recordId, event.kind])).toEqual([['e2e-batch-0', 'expired']]);
    } finally {
      await stopApp(app);
      rmSync(dest, { recursive: true, force: true });
    }
  });
});

// ---------------------------------------------------------------------------------------------
// Fase 6: revisão por IA (AC-03, AC-14 a AC-19, AC-53).
// ---------------------------------------------------------------------------------------------

/** Entradas novas (pastas e arquivos) de uma pasta, para comparar antes e depois. */
function listTree(dir: string): string[] {
  const found: string[] = [];
  const stack = [dir];
  while (stack.length > 0) {
    const next = stack.pop()!;
    let names: string[] = [];
    try {
      names = readdirSync(next);
    } catch {
      continue;
    }
    for (const name of names) {
      const path = join(next, name);
      found.push(path);
      try {
        if (statSync(path).isDirectory()) stack.push(path);
      } catch {
        // sumiu no meio
      }
    }
  }
  return found;
}

/** Sessões que uma chamada da IA teria deixado: a pasta da chamada (`aioson-os-monitor-ai-…`) no nome ou no conteúdo. */
function aiSessionsSince(before: { claude: Set<string>; codex: Set<string> }): string[] {
  const home = process.env.USERPROFILE ?? '';
  const claude = listTree(join(home, '.claude', 'projects')).filter((p) => !before.claude.has(p) && p.includes('aioson-os-monitor-ai'));
  const codex = listTree(join(home, '.codex', 'sessions')).filter((p) => {
    if (before.codex.has(p)) return false;
    try {
      return statSync(p).isFile() && readFileSync(p, 'utf8').includes('aioson-os-monitor-ai');
    } catch {
      return false;
    }
  });
  return [...claude, ...codex];
}

function sessionSnapshot(): { claude: Set<string>; codex: Set<string> } {
  const home = process.env.USERPROFILE ?? '';
  return { claude: new Set(listTree(join(home, '.claude', 'projects'))), codex: new Set(listTree(join(home, '.codex', 'sessions'))) };
}

function aiAuditLines(dataDir: string): Array<Record<string, unknown>> {
  const path = join(dataDir, 'audit.jsonl');
  return existsSync(path) ? readJsonLines(path).filter((line) => line.kind === 'ai-review') : [];
}

test.describe('Aioson OS Monitor AI review', () => {
  test('AC-03 AC-17 crossing the warning scans and asks the AI; without the provider the rules list stays with "Revisão por IA indisponível" and "Tentar de novo"', async () => {
    test.setTimeout(300_000);
    const fixture = buildScanFixture();
    const warning = Math.min(200, Math.ceil(freeGbFromPowerShell()) + 20);
    // PATH só com o Windows: o Codex não é encontrado (nenhuma chamada sai da máquina).
    const systemRoot = process.env.SystemRoot ?? 'C:\\Windows';
    const app = await launchApp(
      { scanRoots: [fixture.root], warningGb: warning, aiProvider: 'codex', aiFallback: false },
      {},
      { ...scanProfile(test.info().outputPath('profile')), PATH: `${systemRoot}\\System32;${systemRoot}` },
    );
    try {
      const main = await app.page('/');
      // AC-03: abrir abaixo do aviso conta como cruzamento e começa a análise automática.
      await expect.poll(async () => (await scanState(main)).report?.trigger ?? null, { timeout: 240_000 }).toBe('warning');
      await navLink(main, 'Revisão').click();
      await expect(main.locator('[data-aioson-id="review-list"]')).toBeVisible({ timeout: 60_000 });

      const banner = main.locator('[data-aioson-id="ai-unavailable"]');
      await expect(banner).toBeVisible({ timeout: 30_000 });
      await expect(banner).toContainText('Revisão por IA indisponível');
      await expect(banner).toContainText('O Codex não está instalado.');
      await expect(banner).toContainText('A lista abaixo usa as explicações fixas de cada regra.');
      await expect(main.locator('[data-aioson-id="ai-meta"]')).toHaveText('IA indisponível · só regras');

      // A lista segue utilizável pelas regras: o detalhe mostra o texto fixo.
      await searchFixture(main, fixture);
      await main.getByRole('button', { name: `Ver detalhe de ${join(fixture.root, 'idle', 'node_modules')}` }).click();
      await expect(main.locator('[data-aioson-id="item-detail"]')).toContainText('Explicação (texto fixo da regra)');
      await expect(main.locator('[data-aioson-id="selection-total"]')).not.toHaveText(/^0 itens/);

      // "Tentar de novo" roda outra vez a mesma lista.
      await banner.getByRole('button', { name: 'Tentar de novo' }).click();
      await expect.poll(() => aiAuditLines(app.dataDir).length, { timeout: 30_000 }).toBe(2);
      await expect(banner).toBeVisible();
      for (const line of aiAuditLines(app.dataDir)) {
        expect(line.provider).toBe('codex');
        expect(line.accepted).toBe(false);
        expect(line.failure).toBe('o Codex não está instalado');
        expect(line.toolCalls).toBe(0);
      }

      // AC-16: a chamada mostrada nas Configurações é o argv real.
      await navLink(main, 'Configurações').click();
      await expect(main.locator('[data-aioson-id="provider-call"]')).toContainText(
        'codex exec --ephemeral --sandbox read-only --output-schema schema.json --json --skip-git-repo-check --ignore-user-config',
      );
    } finally {
      await stopApp(app);
      removeScanFixture(fixture);
    }
  });

  // Smoke do critério de pronto com as CLIs reais (gasta tokens; opt-in: AIOSON_OS_MONITOR_E2E_REAL_AI=1).
  test('AC-14 AC-15 AC-16 AC-17 AC-19 real Claude Code and Codex explain the list from metadata and leave no session behind', async () => {
    test.skip(process.env.AIOSON_OS_MONITOR_E2E_REAL_AI !== '1', 'set AIOSON_OS_MONITOR_E2E_REAL_AI=1 to call the real Claude Code and Codex');
    test.setTimeout(900_000);
    const fixture = buildScanFixture();
    const before = sessionSnapshot();
    const app = await launchApp({ scanRoots: [fixture.root], aiProvider: 'claude', aiFallback: false, aiTimeoutSecs: 300 });
    try {
      const main = await app.page('/');
      await main.locator('[data-aioson-id="topbar"]').getByRole('button', { name: 'Analisar agora' }).click();
      await expect(main.locator('[data-aioson-id="review-list"]')).toBeVisible({ timeout: 240_000 });
      // AC-17: a lista por regras aparece antes, com a IA analisando.
      await expect(main.locator('[data-aioson-id="ai-pending"]')).toBeVisible();
      const meta = main.locator('[data-aioson-id="ai-meta"]');
      await expect(meta).toHaveText(/^IA: Claude Code em \d+ s$/, { timeout: 320_000 });
      test.info().annotations.push({ type: 'claude', description: (await meta.textContent()) ?? '' });

      await searchFixture(main, fixture);
      const rusty = join(fixture.root, 'rusty', 'target');
      const rustyRow = main.locator(`[data-path="${rusty.replaceAll('\\', '\\\\')}"]`);
      await expect(rustyRow.locator('.ai')).toContainText('risco');
      await main.getByRole('button', { name: `Ver detalhe de ${rusty}` }).click();
      const detail = main.locator('[data-aioson-id="item-detail"]');
      await expect(detail).toContainText('Claude Code · só metadados · sem sessão gravada');
      await expect(detail.locator('[data-aioson-id="detail-recommendation"]')).toContainText('risco');
      console.log(`claude explanation: ${await detail.locator('[data-aioson-id="detail-explanation"]').textContent()}`);

      // Codex escolhido nas Configurações vale para a próxima análise.
      await navLink(main, 'Configurações').click();
      await main.getByRole('radio', { name: /Codex/ }).click();
      await main.getByRole('button', { name: 'Salvar configurações' }).click();
      await expect(main.getByText('Configurações salvas.')).toBeVisible();
      await main.locator('[data-aioson-id="topbar"]').getByRole('button', { name: 'Analisar agora' }).click();
      await expect(main.locator('[data-aioson-id="review-list"]')).toBeVisible({ timeout: 240_000 });
      await expect(meta).toHaveText(/^IA: Codex em \d+ s$/, { timeout: 320_000 });
      test.info().annotations.push({ type: 'codex', description: (await meta.textContent()) ?? '' });

      // Log JSON: cada chamada aceita, com tokens e 0 chamadas de ferramenta.
      const lines = aiAuditLines(app.dataDir);
      console.log(`ai audit: ${JSON.stringify(lines)}`);
      expect(lines.map((line) => line.provider)).toEqual(['claude', 'codex']);
      for (const line of lines) {
        expect(line.accepted).toBe(true);
        expect(line.toolCalls).toBe(0);
        expect(Number(line.inputTokens)).toBeGreaterThan(0);
        expect(Number(line.outputTokens)).toBeGreaterThan(0);
        expect(Number(line.reviewedItems)).toBeGreaterThan(0);
      }
      // Nenhuma sessão nova em %USERPROFILE%\.claude\projects nem em %USERPROFILE%\.codex\sessions.
      expect(aiSessionsSince(before)).toEqual([]);
    } finally {
      await stopApp(app);
      removeScanFixture(fixture);
    }
  });
});

interface DockerProbe {
  engine: string;
  task: string | null;
  lastPrune: unknown;
  lastCompaction: unknown;
  runningDistros: string[];
}

function dockerStatusIn(page: Page): Promise<DockerProbe> {
  return page.evaluate(
    () =>
      (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__.invoke('get_docker_status', {
        fresh: true,
      }),
  ) as Promise<DockerProbe>;
}

/** O disco que o Docker Desktop desta máquina configura (`CustomWslDistroDir`), ou o local padrão. */
function configuredDockerDisk(): string | null {
  const store = join(process.env.APPDATA ?? '', 'Docker', 'settings-store.json');
  const custom = existsSync(store) ? (JSON.parse(readFileSync(store, 'utf8')).CustomWslDistroDir as string | undefined) : undefined;
  const path = custom ? join(custom, 'disk', 'docker_data.vhdx') : join(process.env.LOCALAPPDATA ?? '', 'Docker', 'wsl', 'disk', 'docker_data.vhdx');
  return existsSync(path) ? path : null;
}

test.describe('Aioson OS Monitor Docker', () => {
  test('AC-38 AC-56 the Docker screen shows the real docker_data.vhdx from the configured location and its modals cancel without touching Docker', async () => {
    test.setTimeout(240_000);
    const diskPath = configuredDockerDisk();
    test.skip(diskPath === null, 'Docker Desktop has no docker_data.vhdx on this machine');
    const sizeGb = (statSync(diskPath!).size / GB).toLocaleString('pt-BR', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
    const app = await launchApp();
    try {
      const main = await app.page('/');
      await navLink(main, 'Docker').click();
      const diskCell = main.locator('[data-aioson-id="docker-disk"]');
      // A leitura roda docker version/df e wsl; com o engine lento pode passar de 20 s.
      await expect(diskCell).toContainText(diskPath!, { timeout: 120_000 });
      await expect(diskCell).toContainText(`${sizeGb} GB`);
      await expect(main.locator('[data-aioson-id="distro-docker-desktop"]')).toContainText('DockerDesktopData');
      const before = await dockerStatusIn(main);

      // Abre o modal da etapa atual e sai por Esc ou "Cancelar": nada roda (RULE-13).
      let exercised = 0;
      const prune = main.getByRole('button', { name: 'Limpar dentro do Docker…' });
      if (await prune.isVisible()) {
        await prune.click();
        const dialog = main.getByRole('dialog');
        await expect(dialog.getByRole('checkbox', { name: 'Cache de build sem uso' })).toHaveAttribute('aria-checked', 'true');
        await expect(dialog.getByRole('checkbox', { name: 'Imagens órfãs' })).toHaveAttribute('aria-checked', 'true');
        await expect(dialog.getByRole('checkbox', { name: 'Containers parados' })).toHaveAttribute('aria-checked', 'false');
        await main.keyboard.press('Escape');
        await expect(dialog).toHaveCount(0);
        exercised++;
      }
      const stop = main.getByRole('button', { name: 'Parar o Docker…' });
      if (await stop.isVisible()) {
        await stop.click();
        const dialog = main.getByRole('dialog', { name: 'Parar o Docker e o WSL agora?' });
        await expect(dialog).toContainText('todas as distros WSL também param');
        await dialog.getByRole('button', { name: 'Cancelar' }).click();
        await expect(dialog).toHaveCount(0);
        exercised++;
      }
      const compact = main.getByRole('button', { name: 'Compactar o disco virtual…' });
      if (await compact.isVisible()) {
        await compact.click();
        const dialog = main.getByRole('dialog', { name: 'Compactar o disco virtual do Docker?' });
        await expect(dialog.getByRole('button', { name: 'Compactar o disco' })).toBeDisabled();
        await main.keyboard.press('Escape');
        await expect(dialog).toHaveCount(0);
        exercised++;
      }
      expect(exercised).toBeGreaterThan(0);

      const after = await dockerStatusIn(main);
      expect(after.task).toBeNull();
      expect(after.lastPrune).toBeNull();
      expect(after.lastCompaction).toBeNull();
      for (const name of before.runningDistros) expect(after.runningDistros).toContain(name);
    } finally {
      await stopApp(app);
    }
  });

  test('AC-49 opened by the Windows start entry, the app stays in the tray and an isolated run leaves the entry alone', async () => {
    const entryBefore = windowsStartEntry();
    // Interruptor ligado (padrão) e desligado: com a pasta de dados isolada, nenhum dos dois mexe no registro.
    for (const startWithWindows of [true, false]) {
      const app = await launchApp({ startWithWindows }, {}, {}, undefined, ['--minimized']);
      try {
        const tray = await app.page('/tray');
        await expect(tray.getByRole('dialog', { name: 'Aioson OS Monitor na bandeja' })).toHaveCount(1);
        const main = await app.page('/');
        await expect.poll(() => isWindowVisible(main, 'main')).toBe(false);
        // "Abrir o Aioson OS Monitor" na bandeja traz a janela que nasceu escondida.
        await main.evaluate(() =>
          (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<void> } }).__TAURI_INTERNALS__.invoke(
            'open_main_window',
            { route: null },
          ),
        );
        await expect.poll(() => isWindowVisible(main, 'main')).toBe(true);
        expect(windowsStartEntry()).toBe(entryBefore);
      } finally {
        await stopApp(app);
      }
    }
  });
});

test.describe('Aioson OS Monitor first open', () => {
  test('AC-47 AC-51 AC-52 the 5-step tour opens once, walks Painel, Revisão and Docker, the help button reopens it and reduced motion zeroes transitions', async () => {
    const app = await launchApp({}, { 'tour.json': JSON.stringify({ done: false }) });
    try {
      const main = await app.page('/');
      const card = (title: string) => main.getByRole('dialog', { name: title });
      const next = main.getByRole('button', { name: 'Próximo' });

      await expect(card('A régua do C:')).toBeVisible();
      await expect(card('A régua do C:')).toContainText('1 de 5');
      await expect(next).toBeFocused();
      // Foco preso no cartão: Tab a partir do último botão volta ao primeiro.
      await main.keyboard.press('Tab');
      await expect(main.getByRole('button', { name: 'Pular' })).toBeFocused();

      await next.click();
      await expect(card('De onde vem o lixo')).toContainText('2 de 5');
      await next.click();
      await expect(card('A IA explica cada item')).toBeVisible();
      await expect.poll(() => new URL(main.url()).pathname).toBe('/review');
      await next.click();
      await expect(card('Nada sai sem você')).toContainText('4 de 5');
      await main.getByRole('button', { name: 'Voltar' }).click();
      await expect(card('A IA explica cada item')).toContainText('3 de 5');
      await next.click();
      await next.click();
      await expect(card('O maior ocupante: Docker')).toContainText('5 de 5');
      await expect.poll(() => new URL(main.url()).pathname).toBe('/docker');
      await main.getByRole('button', { name: 'Começar' }).click();
      await expect(main.locator('[data-aioson-id="tour-card"]')).toHaveCount(0);
      await expect.poll(() => new URL(main.url()).pathname).toBe('/');
      expect(JSON.parse(readFileSync(join(app.dataDir, 'tour.json'), 'utf8'))).toEqual({ done: true });

      // O botão de ajuda reabre o tour; Esc fecha.
      await main.getByRole('button', { name: 'Como funciona (tour)' }).click();
      await expect(card('A régua do C:')).toBeVisible();
      await main.keyboard.press('Escape');
      await expect(main.locator('[data-aioson-id="tour-card"]')).toHaveCount(0);

      // AC-52: com movimento reduzido, transições e animações vão a 0 ms.
      await main.emulateMedia({ reducedMotion: 'reduce' });
      const motion = await main.evaluate(() => {
        const button = getComputedStyle(document.querySelector('.btn') as Element);
        return { transition: button.transitionDuration, animation: button.animationDuration };
      });
      expect(motion).toEqual({ transition: '0s', animation: '0s' });
    } catch (error) {
      await stopApp(app);
      throw error;
    }
    await killApp(app);

    // Concluído uma vez, o tour não volta sozinho na próxima abertura.
    const again = await launchApp(undefined, {}, {}, app.dataDir);
    try {
      const main = await again.page('/');
      await expect(main.locator('[data-aioson-id="disk-ruler"]')).toBeVisible();
      await main.waitForTimeout(1500);
      await expect(main.locator('[data-aioson-id="tour-card"]')).toHaveCount(0);
    } finally {
      await stopApp(again);
    }
  });
});

/** CPU acumulada (ms) e memória (bytes) do app e dos processos filhos dele (o WebView2). */
function processTreeUsage(pid: number): { cpuMs: number; workingSet: number } {
  const script = `
$all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
$ids = @(${pid}); $queue = @(${pid})
while ($queue.Count -gt 0) { $next = @(); foreach ($p in $queue) { $next += @($all | Where-Object { $_.ParentProcessId -eq $p } | ForEach-Object { $_.ProcessId }) }; $ids += $next; $queue = $next }
$procs = Get-Process -Id $ids -ErrorAction SilentlyContinue
$ErrorActionPreference = 'Stop'
if ($ids[0] -notin $procs.Id) { throw 'The monitored app exited before sampling' }
$cpuMs = ($procs | ForEach-Object { $_.TotalProcessorTime.TotalMilliseconds } | Measure-Object -Sum).Sum
'{0} {1}' -f [math]::Round($cpuMs), ($procs | Measure-Object -Property WorkingSet64 -Sum).Sum`;
  const out = execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' }).trim().split(/\s+/);
  return { cpuMs: Number(out[0]), workingSet: Number(out[1]) };
}

test.describe('Aioson OS Monitor runs light and without elevation', () => {
  test('AC-50 the release binary asks for no elevation and starts from a non-elevated shell', async () => {
    // Sem `requestedExecutionLevel` no manifesto, o Windows roda o app com o token de quem o abriu.
    const binary = readFileSync(EXE).toString('latin1');
    const asksElevation = /requireAdministrator|highestAvailable/.test(binary);
    expect(asksElevation, 'the manifest must not request elevation').toBe(false);
    const shellIsAdmin = execFileSync(
      'powershell',
      ['-NoProfile', '-Command', '([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)'],
      { encoding: 'utf8' },
    ).trim();
    expect(shellIsAdmin, 'run the e2e from a non-elevated shell').toBe('False');
    const app = await launchApp({}, {}, {}, undefined, ['--minimized']);
    try {
      await app.page('/tray');
      expect(app.proc.exitCode).toBeNull();
    } finally {
      await stopApp(app);
    }
  });

  test('AC-05 idle in the tray, the app and its WebView2 use under 1% CPU on average over a minute', async () => {
    test.setTimeout(150_000);
    const app = await launchApp({ ...QUIET_THRESHOLDS }, {}, {}, undefined, ['--minimized']);
    try {
      await app.page('/tray');
      await new Promise((r) => setTimeout(r, 15_000));
      const pid = app.proc.pid as number;
      const before = processTreeUsage(pid);
      const windowMs = 60_000;
      await new Promise((r) => setTimeout(r, windowMs));
      const after = processTreeUsage(pid);
      expect(before.cpuMs).toBeGreaterThan(0);
      expect(after.cpuMs).toBeGreaterThanOrEqual(before.cpuMs);
      const cpuPct = ((after.cpuMs - before.cpuMs) / (windowMs * cpus().length)) * 100;
      expect(cpuPct).toBeLessThan(1);
      expect(after.workingSet).toBeLessThan(before.workingSet * 1.1);
    } finally {
      await stopApp(app);
    }
  });
});
