// Idiomas da interface no binário de release (app-i18n): o idioma inicial segue o Windows, a troca em
// Configurações vale na hora em todas as janelas e nos títulos e continua ao reabrir.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { killApp, launchApp, stopApp } from './release-app';

/** Idioma de exibição do Windows de quem roda o teste (o mesmo que o app lê). */
function windowsDisplayLanguage(): string {
  return execFileSync('powershell', ['-NoProfile', '-Command', '(Get-UICulture).Name'], { encoding: 'utf8' }).trim();
}

/** Título nativo de uma janela do app, lido pelo backend do Tauri. */
function windowTitle(page: Page, label: string): Promise<string> {
  return page.evaluate(
    (l) =>
      (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<string> } }).__TAURI_INTERNALS__.invoke(
        'plugin:window|title',
        { label: l },
      ),
    label,
  );
}

/** Espaço livre do C: em GB, pelo PowerShell (independente do app). */
function freeGb(): number {
  const out = execFileSync('powershell', ['-NoProfile', '-Command', '(Get-PSDrive C).Free'], { encoding: 'utf8' });
  return Number(out.trim()) / 1024 ** 3;
}

/**
 * As notificações que o Windows guardou (o XML de cada uma, da mais nova à mais antiga). O binário
 * de `target\release` não tem identidade de app instalado, então o Windows as guarda no banco geral.
 */
async function recentToasts(): Promise<string[]> {
  const { DatabaseSync } = await import('node:sqlite');
  const file = join(process.env.LOCALAPPDATA ?? '', 'Microsoft', 'Windows', 'Notifications', 'wpndatabase.db');
  const db = new DatabaseSync(file, { readOnly: true });
  try {
    const rows = db.prepare('SELECT Payload FROM Notification ORDER BY ArrivalTime DESC LIMIT 20').all() as { Payload: Uint8Array }[];
    return rows.map((row) => Buffer.from(row.Payload).toString('utf8'));
  } finally {
    db.close();
  }
}

function mainNav(page: Page) {
  return page.getByRole('navigation', { name: /^(Navegação principal|Main navigation)$/ });
}

/** Caractere privado que o Git Bash grava no lugar de `:` (pasta criada por engano). */
const PRIVATE_COLON = '';
const DAY_MS = 24 * 60 * 60 * 1000;

/** Marcas de texto português: acentos e palavras comuns que não existem em inglês. */
const PORTUGUESE =
  /[ãõçáéíóúâêôà]|\b(de|da|dos|das|para|com|sem|uma|ou|em|na|nas|nos|que|mais|ainda|agora|limpeza|lote|quarentena|varredura|regra|regras|pasta|apagar|apagado|restaurar|marcar|desmarcar|livres|dias|hoje|ontem|itens|nenhum|nenhuma|aviso|ativo|projeto|maiores|fontes|revisar|confirmar|cancelar|analisar|painel|salvar|voltar|fechar|pular|ignorar|sempre|desfazer|nunca|lista|tudo|nada|abrir|ver|detalhe|tamanho|idade|motivo|proteger|protegido|liberado|liberados|incerto|incertos|pronto|pronta|buscar|filtrar|todos|todas)\b/i;

/**
 * Texto visível da tela atual sem caminhos nem identificadores com ponto ou hífen (nomes reais da máquina);
 * devolve o trecho em português, se houver.
 */
async function portugueseIn(page: Page, scope = '#view'): Promise<string | null> {
  const text = await page.locator(scope).first().innerText();
  // O controle de idioma mostra cada idioma pelo próprio nome (AC-app-i18n-03).
  const cleaned = text
    .replaceAll('Português (Brasil)', ' ')
    .replace(/[A-Za-z]:\\\S*/g, ' ')
    .replace(/%[A-Z_]+%\\?\S*/g, ' ')
    .replace(/\b[\w-]+(\.[\w-]+)+\b/g, ' ')
    // Nomes de projeto com hífen ("aioson-com"); só ASCII, então "pré-marcados" continua pego.
    .replace(/\b[a-z0-9]+(-[a-z0-9]+)+\b/gi, ' ');
  const line = cleaned.split('\n').find((l) => PORTUGUESE.test(l));
  return line?.trim() ?? null;
}

/**
 * Textos cortados: botões, links, rótulos, cabeçalhos e chips visíveis cujo conteúdo passa da própria
 * caixa (largura, ou altura quando a caixa esconde o excesso). Caminhos ficam de fora: são cortados de
 * propósito com reticências.
 */
async function clippedIn(page: Page, scope = 'body'): Promise<string[]> {
  return page
    .locator(scope)
    .first()
    .evaluate((root) => {
      const found: string[] = [];
      const selector = 'button, a, label, th, h1, h2, h3, h4, legend, .chip, .btn, [role="tab"]';
      for (const el of root.querySelectorAll<HTMLElement>(selector)) {
        const text = el.innerText.trim();
        if (!text || el.getClientRects().length === 0 || /[\\/]/.test(text)) continue;
        const style = getComputedStyle(el);
        const wide = el.scrollWidth > el.clientWidth + 1;
        const tall = style.overflowY !== 'visible' && el.scrollHeight > el.clientHeight + 1;
        if (wide || tall) found.push(text.replace(/\s+/g, ' ').slice(0, 80));
      }
      return found;
    });
}

type Lang = 'pt' | 'en';

/** As telas da janela principal: o link da navegação em cada idioma e, se for o caso, o link interno. */
const SCREENS: { name: string; nav: Record<Lang, string>; inner?: string }[] = [
  { name: 'dashboard', nav: { pt: 'Painel', en: 'Dashboard' } },
  { name: 'health', nav: { pt: 'Saúde', en: 'Health' } },
  { name: 'away-report', nav: { pt: 'Saúde', en: 'Health' }, inner: '[data-aioson-id="link-away-report"]' },
  { name: 'pressure-settings', nav: { pt: 'Saúde', en: 'Health' }, inner: '[data-aioson-id="link-pressure-settings"]' },
  { name: 'review', nav: { pt: 'Revisão', en: 'Review' } },
  { name: 'docker', nav: { pt: 'Docker', en: 'Docker' } },
  { name: 'quarantine', nav: { pt: 'Quarentena', en: 'Quarantine' } },
  { name: 'history', nav: { pt: 'Histórico', en: 'History' } },
  { name: 'settings', nav: { pt: 'Configurações', en: 'Settings' } },
];

/**
 * Passa por todas as telas no idioma dado: guarda uma captura de cada uma (revisão visual), junta os
 * textos cortados e, em inglês, o trecho em português de cada tela.
 */
async function sweep(main: Page, lang: Lang, shot: (name: string) => string): Promise<{ clipped: string[]; portuguese: string[] }> {
  const clipped: string[] = [];
  const portuguese: string[] = [];
  for (const screen of SCREENS) {
    await mainNav(main).getByRole('link', { name: screen.nav[lang], exact: true }).click();
    if (screen.inner) await main.locator(screen.inner).click();
    if (screen.name === 'docker') await expect(main.locator('[data-aioson-id="docker-loading"]')).toHaveCount(0, { timeout: 60_000 });
    if (screen.name === 'health') await expect(main.getByText(/· \d{1,2}:\d{2}:\d{2}( [AP]M)?$/).first()).toBeVisible({ timeout: 15_000 });
    await main.waitForTimeout(800);
    await main.screenshot({ path: shot(`${lang}-${screen.name}`), fullPage: true });
    clipped.push(...(await clippedIn(main)).map((text) => `${screen.name}: ${text}`));
    if (lang === 'en') {
      const line = await portugueseIn(main, 'body');
      if (line) portuguese.push(`${screen.name}: ${line}`);
    }
  }
  return { clipped, portuguese };
}

function writeFixtureFile(path: string, content: string | number): void {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, typeof content === 'number' ? Buffer.alloc(content) : content);
}

/** Recua as datas da árvore: o projeto fica inativo para a varredura. */
function ageTree(path: string, days: number): void {
  const when = new Date(Date.now() - days * DAY_MS);
  const walk = (p: string) => {
    if (statSync(p).isDirectory()) for (const name of readdirSync(p)) walk(join(p, name));
    utimesSync(p, when, when);
  };
  walk(path);
}

/** Projeto inativo com node_modules, dist com `.git` (protegido) e uma pasta criada por engano. */
function buildEnglishFixture(): { root: string; nodeModules: string; dist: string; stray: string } {
  const root = resolve('test-results', `e2e-i18n-fixture-${Date.now()}`);
  const at = (relative: string) => join(root, relative);
  writeFixtureFile(at('idle/package.json'), '{}');
  writeFixtureFile(at('idle/src/index.ts'), 'export {};');
  writeFixtureFile(at('idle/node_modules/a/index.js'), 1024 * 1024);
  writeFixtureFile(at('site/package.json'), '{}');
  writeFixtureFile(at('site/dist/index.html'), 2048);
  writeFixtureFile(at('site/dist/.git/HEAD'), 'ref: refs/heads/gh-pages');
  writeFixtureFile(at('online/package.json'), '{}');
  writeFixtureFile(at(`online/C${PRIVATE_COLON}/Program Files/x.txt`), 'x');
  ageTree(root, 40);
  const win = (relative: string) => at(relative).replaceAll('/', '\\');
  return { root, nodeModules: win('idle/node_modules'), dist: win('site/dist'), stray: win(`online/C${PRIVATE_COLON}`) };
}

test.describe('app-i18n release binary', () => {
  test('AC-app-i18n-01 AC-app-i18n-02 with no saved choice the app opens in the Windows display language', async () => {
    // Arquivo de configurações sem idioma (como os de antes desta feature).
    const app = await launchApp('{ "version": 1, "aiProvider": "none" }');
    try {
      const main = await app.page('/');
      const isPortuguese = windowsDisplayLanguage().toLowerCase().startsWith('pt');
      await expect(mainNav(main).getByRole('link', { name: isPortuguese ? 'Configurações' : 'Settings', exact: true })).toBeVisible();
      expect(await main.evaluate(() => document.documentElement.lang)).toBe(isPortuguese ? 'pt-BR' : 'en');
    } finally {
      await stopApp(app);
    }
  });

  test('AC-app-i18n-03 AC-app-i18n-04 choosing English switches every window and the window titles live and survives a reopen', async () => {
    const app = await launchApp({});
    let reopened: Awaited<ReturnType<typeof launchApp>> | null = null;
    try {
      const main = await app.page('/');
      const tray = await app.page('/tray');
      const alert = await app.page('/alert');
      expect(await windowTitle(main, 'tray')).toBe('Aioson OS Monitor · bandeja');
      expect(await windowTitle(main, 'alert')).toBe('Aioson OS Monitor · emergência');

      await mainNav(main).getByRole('link', { name: 'Configurações', exact: true }).click();
      const language = main.getByRole('group', { name: 'Idioma' });
      await expect(language.getByRole('button')).toHaveText(['Português (Brasil)', 'English']);
      await expect(language.getByRole('button', { name: 'Português (Brasil)' })).toHaveAttribute('aria-pressed', 'true');

      await language.getByRole('button', { name: 'English' }).click();
      await expect(main.getByRole('heading', { name: 'Limits and reading' })).toBeVisible();
      await expect(main.getByRole('group', { name: 'Language' }).getByRole('button', { name: 'English' })).toHaveAttribute('aria-pressed', 'true');
      await expect(mainNav(main).getByRole('link', { name: 'Settings', exact: true })).toBeVisible();
      await expect(main.locator('#top-title')).toHaveText('Settings');
      // As outras janelas (popover e emergência) recebem a troca sem reabrir.
      await expect.poll(() => tray.evaluate(() => document.documentElement.lang)).toBe('en');
      await expect.poll(() => alert.evaluate(() => document.documentElement.lang)).toBe('en');
      await expect.poll(() => windowTitle(main, 'tray')).toBe('Aioson OS Monitor · tray');
      expect(await windowTitle(main, 'alert')).toBe('Aioson OS Monitor · emergency');

      const saved = JSON.parse(readFileSync(join(app.dataDir, 'settings.json'), 'utf8'));
      expect(saved.language).toBe('en');

      await killApp(app);
      reopened = await launchApp(undefined, {}, {}, app.dataDir);
      const again = await reopened.page('/');
      await expect(mainNav(again).getByRole('link', { name: 'Settings', exact: true })).toBeVisible();
      expect(await windowTitle(again, 'tray')).toBe('Aioson OS Monitor · tray');
    } finally {
      if (reopened) await stopApp(reopened);
      else await stopApp(app);
    }
  });

  test('AC-app-i18n-05 after switching to English the next disk notification has English title, body and buttons', async () => {
    // Começa saudável em pt-BR; depois da troca, um crítico acima do livre cruza na hora.
    const free = freeGb();
    const critical = Math.ceil(free) + 1;
    const app = await launchApp({ warningGb: Math.max(1, Math.floor(free) - 2), criticalGb: 0.5 });
    try {
      const main = await app.page('/');
      await mainNav(main).getByRole('link', { name: 'Configurações', exact: true }).click();
      await main.getByRole('group', { name: 'Idioma' }).getByRole('button', { name: 'English' }).click();
      await expect(main.getByRole('heading', { name: 'Limits and reading' })).toBeVisible();

      await main.getByLabel('Warning', { exact: true }).fill(String(critical + 1));
      await main.getByLabel('Critical', { exact: true }).fill(String(critical));
      await main.getByRole('button', { name: 'Save settings' }).click();
      await expect(main.getByText('Settings saved.')).toBeVisible();

      const title = `C: below ${critical} GB`;
      await expect.poll(async () => (await recentToasts()).find((xml) => xml.includes(title)) ?? '', { timeout: 15_000 }).toContain(title);
      const toast = (await recentToasts()).find((xml) => xml.includes(title)) ?? '';
      expect(toast).toContain(' GB free. ');
      // AC-app-i18n-08: o espaço livre da notificação sai com ponto decimal em inglês.
      expect(toast).toMatch(/\d+\.\d GB free\. /);
      expect(toast).toContain('<action content="Review" arguments="review"/>');
      expect(toast).toContain('<action content="Later" arguments="later"/>');
      expect(toast).not.toMatch(/livres|Revisar|Depois/);
    } finally {
      await stopApp(app);
    }
  });

  test("AC-app-i18n-08 in English the screens show '3.9 GB', '12/09/2026' and '2:05 PM' and the GB fields take '12.5'", async () => {
    // Um lote de 9/12/2026 às 14:05 (hora local) que liberou 3,9 GB, para o Histórico.
    const finishedAt = new Date(2026, 11, 9, 14, 5).getTime();
    const batch = {
      id: 'e2e-i18n-format',
      origin: 'manual',
      status: 'done',
      trigger: 'manual',
      confirmedAtMs: finishedAt - 60_000,
      finishedAtMs: finishedAt,
      freeBeforeBytes: 10 * 1024 ** 3,
      freeAfterBytes: Math.round(13.9 * 1024 ** 3),
      freedBytes: Math.round(3.9 * 1024 ** 3),
      quarantinedBytes: 0,
      cancelRequested: false,
      items: [],
      interruptedAtMs: null,
      recovery: null,
    };
    const app = await launchApp({ language: 'en', warningGb: 12.5, criticalGb: 4.5 }, { 'history.jsonl': `${JSON.stringify(batch)}\n` });
    try {
      const main = await app.page('/');
      const today = new Date();
      const pad = (n: number) => String(n).padStart(2, '0');
      await expect(main.locator('.page-ctx')).toContainText(`${pad(today.getMonth() + 1)}/${pad(today.getDate())}/${today.getFullYear()}`);
      // Painel e popover da bandeja: o espaço livre com uma casa e ponto decimal.
      const freeNow = main.locator('[data-aioson-id="free-now"]');
      await expect(freeNow).toHaveAttribute('data-free-gb', /\d/);
      await expect(freeNow).toHaveText(/^\s*\d+\.\d\D/);
      const freeGb = Number(await freeNow.getAttribute('data-free-gb'));
      const shownGb = Number(/\d+\.\d/.exec(await freeNow.innerText())?.[0]);
      expect(Math.abs(shownGb - freeGb)).toBeLessThanOrEqual(0.051);
      const tray = await app.page('/tray');
      await expect(tray.locator('.pnum')).toHaveText(/^\d+\.\d$/);

      // Histórico: data en-US com relógio de 12 h e o tamanho com ponto.
      await mainNav(main).getByRole('link', { name: 'History', exact: true }).click();
      const row = main.locator('[data-aioson-id="history-table"] tbody tr.clickable').first();
      await expect(row).toContainText('12/09/2026 2:05 PM');
      await expect(row).toContainText('+3.9 GB');

      // Saúde: a hora da última leitura de pressão com segundos e AM/PM.
      await mainNav(main).getByRole('link', { name: 'Health', exact: true }).click();
      await expect(main.getByText(/· \d{1,2}:\d{2}:\d{2} [AP]M$/).first()).toBeVisible({ timeout: 15_000 });

      // Configurações: os campos de GB mostram e aceitam o ponto; a vírgula digitada vira ponto.
      await mainNav(main).getByRole('link', { name: 'Settings', exact: true }).click();
      const warning = main.getByLabel('Warning', { exact: true });
      await expect(warning).toHaveValue('12.5');
      await expect(main.getByLabel('Critical', { exact: true })).toHaveValue('4.5');
      await warning.fill('13,5');
      await expect(warning).toHaveValue('13.5');
      await main.getByLabel('Critical', { exact: true }).fill('');
      await main.getByLabel('Critical', { exact: true }).blur();
      await expect(main.getByText('Use a number in GB, e.g. 5 or 4.5.')).toBeVisible();
    } finally {
      await stopApp(app);
    }
  });

  test('AC-app-i18n-06 AC-app-i18n-07 AC-app-i18n-15 in English a scan, the review, the cleanup, History, Quarantine and the tour show no Portuguese', async () => {
    test.skip(!existsSync('D:\\'), 'the quarantine part needs a D: drive');
    test.setTimeout(420_000);
    const fixture = buildEnglishFixture();
    const dest = join('D:\\CleanDev', `e2e-i18n-${Date.now()}`);
    const app = await launchApp({ language: 'en', scanRoots: [fixture.root], quarantineDir: dest });
    try {
      const main = await app.page('/');
      await expect(main.locator('[data-aioson-id="widget-attention"]')).toBeVisible();
      expect(await portugueseIn(main), 'Dashboard').toBeNull();

      // Varredura: a lista, as regras e o motivo de proteção em inglês; caminhos iguais.
      await main.locator('[data-aioson-id="topbar"]').getByRole('button', { name: 'Analyze now' }).click();
      await expect(main).toHaveURL(/\/review$/);
      await expect(main.locator('[data-aioson-id="review-list"]')).toBeVisible({ timeout: 300_000 });
      await main.getByRole('searchbox', { name: 'Search by path or rule' }).fill(fixture.root.split('\\').pop() ?? '');
      await main.getByRole('button', { name: `View details of ${fixture.nodeModules}` }).click();
      const detail = main.locator('[data-aioson-id="item-detail"]');
      await expect(detail).toContainText('Explanation (fixed rule text)');
      await expect(detail).toContainText('node_modules with package.json in the parent: dependencies installed by npm, pnpm or yarn.');
      await expect(detail).toContainText('A fresh install (npm, pnpm or yarn install) brings everything back.');
      await expect(detail).toContainText('Deleted for good. Frees C: right away.');
      expect(await portugueseIn(main), 'Review').toBeNull();
      await main.getByRole('button', { name: `View details of ${fixture.dist}` }).click();
      await expect(detail).toContainText('Contains .git: git repository.');

      // Lote: o node_modules sai de vez e a pasta criada por engano vai para a quarentena no D:.
      const stray = fixture.stray.replace(PRIVATE_COLON, ':');
      await main.getByRole('button', { name: 'Unselect all' }).first().click();
      await main.getByRole('checkbox', { name: `Select ${fixture.nodeModules}` }).click();
      await main.getByRole('checkbox', { name: `Select ${stray}` }).click();
      await main.locator('[data-aioson-id="action-review-confirm"]').click();
      const modal = main.getByRole('dialog');
      await expect(modal).toContainText(dest);
      expect(await portugueseIn(main, '[role="dialog"]'), 'Batch modal').toBeNull();
      await modal.getByRole('button', { name: /^Clean / }).click();
      await expect(main.locator('[data-aioson-id="batch-result"]')).toBeVisible({ timeout: 120_000 });
      expect(existsSync(fixture.nodeModules)).toBe(false);
      expect(await portugueseIn(main), 'Cleanup').toBeNull();

      await mainNav(main).getByRole('link', { name: 'History', exact: true }).click();
      await expect(main.locator('[data-aioson-id="history-table"] tbody tr.clickable').first()).toBeVisible();
      expect(await portugueseIn(main), 'History').toBeNull();

      await mainNav(main).getByRole('link', { name: 'Quarantine', exact: true }).click();
      const row = main.locator('[data-aioson-id="quarantine-table"] tbody tr');
      await expect(row).toHaveCount(1);
      await expect(row).toContainText(stray);
      await expect(row.getByRole('button', { name: 'Restore' })).toBeVisible();
      expect(await portugueseIn(main), 'Quarantine').toBeNull();

      await mainNav(main).getByRole('link', { name: 'Dashboard', exact: true }).click();
      await expect(main.locator('[data-aioson-id="widget-last-cleanup"]')).toBeVisible();
      expect(await portugueseIn(main), 'Dashboard after the batch').toBeNull();

      // Tour reaberto pelo botão de ajuda: todos os passos em inglês.
      await main.locator('[data-aioson-id="tour-reopen"]').click();
      const tour = main.locator('[data-aioson-id="tour-card"]');
      await expect(tour).toContainText('The C: ruler');
      for (let step = 0; step < 6; step += 1) {
        expect(await portugueseIn(main, '[data-aioson-id="tour-card"]'), `Tour step ${step + 1}`).toBeNull();
        if ((await main.locator('[data-aioson-id="tour-card"]').count()) === 0) break;
        await main.locator('[data-aioson-id="tour-next"]').click();
        if ((await main.locator('[data-aioson-id="tour-card"]').count()) === 0) break;
      }
    } finally {
      await stopApp(app);
      rmSync(fixture.root, { recursive: true, force: true });
      rmSync(dest, { recursive: true, force: true });
    }
  });

  test('AC-app-i18n-06 in English Health, the away report, Docker, the pressure settings, the tray popover and the emergency window show no Portuguese', async () => {
    test.setTimeout(180_000);
    const app = await launchApp({ language: 'en' });
    try {
      const main = await app.page('/');
      // Painel com a faixa de pressão (antes excluída da verificação) e o topo com o estado da memória.
      await expect(main.locator('[data-aioson-id="pressure-strip"]')).toBeVisible({ timeout: 15_000 });
      expect(await portugueseIn(main), 'Dashboard with the pressure strip').toBeNull();
      expect(await portugueseIn(main, '[data-aioson-id="topbar"]'), 'Top bar').toBeNull();

      // Saúde com a primeira leitura real de memória, CPU e processos.
      await mainNav(main).getByRole('link', { name: 'Health', exact: true }).click();
      await expect(main.locator('#top-title')).toHaveText('Health');
      await expect(main.getByText(/· \d{1,2}:\d{2}:\d{2} [AP]M$/).first()).toBeVisible({ timeout: 15_000 });
      expect(await portugueseIn(main), 'Health').toBeNull();

      // Relatório da ausência (sem ausência registrada: o estado vazio).
      await main.locator('[data-aioson-id="link-away-report"]').click();
      await expect(main.locator('[data-aioson-id="report-none"], [data-aioson-id="report-empty"], [data-aioson-id="report-summary"]').first()).toBeVisible();
      expect(await portugueseIn(main), 'Away report').toBeNull();

      // Configurações de pressão.
      await mainNav(main).getByRole('link', { name: 'Health', exact: true }).click();
      await main.locator('[data-aioson-id="link-pressure-settings"]').click();
      await expect(main.locator('[data-aioson-id="action-save-pressure"]')).toBeVisible();
      expect(await portugueseIn(main), 'Pressure settings').toBeNull();

      // Docker depois da leitura (rodando, parado ou ausente: qualquer um em inglês).
      await mainNav(main).getByRole('link', { name: 'Docker', exact: true }).click();
      await expect(main.locator('#top-title')).toHaveText('Docker');
      await expect(main.locator('[data-aioson-id="docker-loading"]')).toHaveCount(0, { timeout: 60_000 });
      expect(await portugueseIn(main), 'Docker').toBeNull();

      // Popover da bandeja e janela de emergência (sem contagem: o estado de espera).
      const tray = await app.page('/tray');
      await expect(tray.locator('[data-aioson-id="tray-popover"]')).toBeVisible();
      await expect(tray.locator('[data-aioson-id="tray-memory"]')).toBeVisible({ timeout: 15_000 });
      expect(await portugueseIn(tray, '[data-aioson-id="tray-popover"]'), 'Tray popover').toBeNull();
      const alert = await app.page('/alert');
      await expect(alert.locator('[data-aioson-id="emergency-alert"]')).toBeVisible();
      expect(await portugueseIn(alert, '[data-aioson-id="emergency-alert"]'), 'Emergency window').toBeNull();
    } finally {
      await stopApp(app);
    }
  });

  test('AC-app-i18n-13 every screen, the away modal, the tray popover and the emergency window switch pt to en live with no Portuguese in English and nothing clipped in either language', async () => {
    test.setTimeout(300_000);
    const shots = test.info().outputPath('screens');
    mkdirSync(shots, { recursive: true });
    const shot = (name: string) => join(shots, `${name}.png`);
    const app = await launchApp({});
    try {
      const main = await app.page('/');
      const tray = await app.page('/tray');
      const alert = await app.page('/alert');
      await expect(main.locator('[data-aioson-id="pressure-strip"]')).toBeVisible({ timeout: 15_000 });

      const small = async (lang: Lang) => {
        await expect(tray.locator('[data-aioson-id="tray-memory"]')).toBeVisible({ timeout: 15_000 });
        await tray.screenshot({ path: shot(`${lang}-tray`) });
        await alert.screenshot({ path: shot(`${lang}-alert`) });
        const clipped = [
          ...(await clippedIn(tray)).map((text) => `tray: ${text}`),
          ...(await clippedIn(alert)).map((text) => `alert: ${text}`),
        ];
        const portuguese = lang === 'en' ? [await portugueseIn(tray, 'body'), await portugueseIn(alert, 'body')].filter(Boolean) : [];
        return { clipped, portuguese };
      };
      const awayModal = async (lang: Lang) => {
        await mainNav(main).getByRole('link', { name: lang === 'pt' ? 'Saúde' : 'Health', exact: true }).click();
        await main.locator('[data-aioson-id="away-open"]').click();
        const modal = main.locator('[data-aioson-id="away-modal"]');
        await expect(modal).toBeVisible();
        await main.screenshot({ path: shot(`${lang}-away-modal`) });
        const clipped = (await clippedIn(main, '[data-aioson-id="away-modal"]')).map((text) => `away modal: ${text}`);
        const portuguese = lang === 'en' ? [await portugueseIn(main, '[data-aioson-id="away-modal"]')].filter(Boolean) : [];
        await main.keyboard.press('Escape');
        await expect(modal).toHaveCount(0);
        return { clipped, portuguese };
      };

      // Português: tudo cabe.
      const pt = await sweep(main, 'pt', shot);
      const ptSmall = await small('pt');
      const ptModal = await awayModal('pt');
      expect([...pt.clipped, ...ptSmall.clipped, ...ptModal.clipped], 'clipped in pt-BR').toEqual([]);

      // Troca ao vivo para inglês: nenhuma janela reabre.
      await mainNav(main).getByRole('link', { name: 'Configurações', exact: true }).click();
      await main.getByRole('group', { name: 'Idioma' }).getByRole('button', { name: 'English' }).click();
      await expect(mainNav(main).getByRole('link', { name: 'Settings', exact: true })).toBeVisible();
      await expect.poll(() => tray.evaluate(() => document.documentElement.lang)).toBe('en');
      await expect.poll(() => alert.evaluate(() => document.documentElement.lang)).toBe('en');

      const en = await sweep(main, 'en', shot);
      const enSmall = await small('en');
      const enModal = await awayModal('en');
      expect([...en.portuguese, ...enSmall.portuguese, ...enModal.portuguese], 'Portuguese in English').toEqual([]);
      expect([...en.clipped, ...enSmall.clipped, ...enModal.clipped], 'clipped in English').toEqual([]);

      // E de volta ao português, ao vivo.
      await mainNav(main).getByRole('link', { name: 'Settings', exact: true }).click();
      await main.getByRole('group', { name: 'Language' }).getByRole('button', { name: 'Português (Brasil)' }).click();
      await expect(mainNav(main).getByRole('link', { name: 'Configurações', exact: true })).toBeVisible();
      await expect(main.locator('#top-title')).toHaveText('Configurações');
      await expect.poll(() => tray.evaluate(() => document.documentElement.lang)).toBe('pt-BR');
      await mainNav(main).getByRole('link', { name: 'Saúde', exact: true }).click();
      await expect(main.locator('#top-title')).toHaveText('Saúde');
      await expect(main.locator('[data-aioson-id="pressure-strip"], [data-aioson-id="link-pressure-settings"]').first()).toBeVisible();
    } finally {
      await stopApp(app);
    }
  });
});
