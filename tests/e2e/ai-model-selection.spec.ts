import { expect, test } from '@playwright/test';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmdirSync, utimesSync, writeFileSync } from 'node:fs';
import { freemem, tmpdir, totalmem } from 'node:os';
import { rm } from 'node:fs/promises';
import { join } from 'node:path';
import { invokeIn, killApp, launchApp, navLink, stopApp } from './release-app';

// A WebView2 process may still hold its profile when the next release instance starts.
const profiles = new Set<string>();
const quarantines = new Set<string>();
function isolatedQuarantine() {
  const folder = mkdtempSync(join(process.env.MONITOR_TEST_QUARANTINE_ROOT ?? 'D:\\', 'monitor-models-'));
  quarantines.add(folder);
  return folder;
}

function freshWebView() {
  const profile = mkdtempSync(join(tmpdir(), 'monitor-models-webview-'));
  profiles.add(profile);
  return { WEBVIEW2_USER_DATA_FOLDER: profile, AIOSON_OS_MONITOR_PLAY_ROOT_PID: '4294967295' };
}

test.afterEach(async () => {
  for (const folder of quarantines) {
    rmdirSync(folder);
    quarantines.delete(folder);
  }
  for (const profile of profiles) {
    await rm(profile, { recursive: true, force: true, maxRetries: 9, retryDelay: 180 });
    profiles.delete(profile);
  }
});

test.describe('Model catalog', () => {
  test('AC-MS-01 AC-MS-02 AC-MS-03 AC-MS-10 catalog loads and refreshes both CLI lists without enabling analyses', async () => {
    // The saved setting is off for the whole test. Only a draft may discover models.
    const app = await launchApp({
      aiProvider: 'none', aiFallback: true, scanRoots: [], warningGb: 2, criticalGb: 1, quarantineDir: isolatedQuarantine(),
      aiModels: { claude: { model: 'withdrawn-fixture', effort: 'low' }, codex: { model: null, effort: null } },
    }, {}, freshWebView());
    try {
      const main = await app.page('/');
      await navLink(main, 'Configurações').click();
      const section = main.locator('#sec-ia');
      const refresh = section.getByRole('button', { name: 'Atualizar modelos' });
      await expect(refresh).toBeDisabled();
      await expect(section.locator('[data-catalog]')).toHaveCount(0);
      await section.getByRole('radio', { name: /Claude Code/ }).check();
      const claude = section.locator('[data-catalog="claude"]');
      const codex = section.locator('[data-catalog="codex"]');
      await expect(claude).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
      await expect(claude.locator('#claudeModel')).toHaveValue('withdrawn-fixture');
      await expect(claude.locator('#claudeStatus')).toContainText('está indisponível');
      await expect(section.locator('#backup-help')).toContainText('Escolha um modelo do Codex');
      await expect(section.locator('[data-attempt]')).toHaveCount(0);
      for (const list of [claude, codex]) {
        await expect(list).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
        const model = list.locator('select').first();
        await expect(model).toBeVisible();
        const names = await model.locator('option:enabled').evaluateAll((entries) => entries.slice(1).map((option) => (option as HTMLOptionElement).value));
        expect(names.length).toBeGreaterThan(0);
        expect(new Set(names).size).toBe(names.length);
        expect(names.join(' ')).not.toContain('persistent');
        console.log(await list.getAttribute('data-catalog'), names.length, 'models');
        await model.selectOption(names[0]);
        expect(await list.locator('select').last().locator('option').allTextContents()).not.toContain('persistent');
      }
      await section.evaluate((node) => node.scrollIntoView({ block: 'start' }));
      const fonts = await main.evaluate(async () => {
        await document.fonts.ready;
        return [...document.fonts].filter((face) => face.status === 'loaded').map((face) => face.family).join(',');
      });
      expect(fonts).toContain('Inter Variable');
      expect(fonts).toContain('JetBrains Mono Variable');
      expect(await section.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
      await main.screenshot({ path: test.info().outputPath('catalog.png') });
      const chosen = await claude.locator('#claudeModel').inputValue();
      await refresh.click();
      await expect(claude).toHaveAttribute('data-state', 'loading');
      await expect(codex).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
      await expect(claude).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
      await expect(claude.locator('#claudeModel')).toHaveValue(chosen);
      await section.getByRole('radio', { name: /Sem IA/ }).check();
      await expect(refresh).toBeDisabled();
      await expect(section.locator('[data-catalog]')).toHaveCount(0);
    } finally {
      await stopApp(app);
    }
  });

  test('AC-MS-01 AC-MS-03 catalog reports a missing executable and allows retry', async () => {
    const root = process.env.SystemRoot ?? 'C:\\Windows';
    const app = await launchApp(
      { aiProvider: 'none', aiFallback: false, scanRoots: [], warningGb: 2, criticalGb: 1, quarantineDir: isolatedQuarantine() },
      {},
      { ...freshWebView(), PATH: `${root}\\System32;${root}` },
    );
    try {
      const main = await app.page('/');
      await navLink(main, 'Configurações').click();
      const section = main.locator('#sec-ia');
      await section.getByRole('radio', { name: /Codex/ }).check();
      const codex = section.locator('[data-catalog="codex"]');
      await expect(codex).toHaveAttribute('data-state', 'notInstalled');
      await expect(codex).toContainText('O Codex não está instalado.');
      await section.evaluate((node) => node.scrollIntoView({ block: 'start' }));
      await main.screenshot({ path: test.info().outputPath('catalog-unavailable.png') });
      await codex.getByRole('button', { name: 'Tentar de novo com Codex' }).click();
      await expect(codex).toHaveAttribute('data-state', 'notInstalled');
      await expect(main.getByRole('button', { name: 'Salvar configurações' })).toBeEnabled();
    } finally {
      await stopApp(app);
    }
  });
});

test('AC-MS-03 AC-MS-04 AC-MS-05 AC-MS-06 AC-MS-07 AC-MS-08 AC-MS-09 AC-MS-10 AC-MS-17 settings persist both choices and preserve the draft across UI changes', async () => {
  test.setTimeout(150_000);
  const quarantineDir = isolatedQuarantine();
  let app = await launchApp(
    { aiProvider: 'none', aiFallback: true, scanRoots: [], quarantineDir, warningGb: 2, criticalGb: 1, startWithWindows: false },
    { 'pressure.json': JSON.stringify({ autoClean: false, aiAdvisor: false }) },
    freshWebView(),
  );
  const saved = () => JSON.parse(readFileSync(join(app.dataDir, 'settings.json'), 'utf8'));
  try {
    let main = await app.page('/');
    await navLink(main, 'Configurações').click();
    const section = main.locator('#sec-ia');
    const order = section.locator('[data-aioson-id="preview-attempts"]');
    const model = section.locator('#codexModel');
    const backup = section.locator('#claudeModel');
    const save = main.locator('[data-aioson-id="action-save-settings"]');
    await section.getByRole('radio', { name: /Codex/ }).check();
    await expect(model).toBeEnabled({ timeout: 30_000 });
    await expect(backup).toBeEnabled({ timeout: 30_000 });
    await model.focus();
    await main.keyboard.press('Tab');
    await expect(section.getByRole('switch')).toBeFocused();
    await model.selectOption('gpt-6-luna');
    await section.locator('#codexEffort').selectOption('high');
    await expect(section.locator('#backup-help')).toContainText('Escolha um modelo do Claude Code');
    await expect(order.locator('[data-attempt]')).toHaveCount(1);
    await expect(order.locator('code')).toContainText('--model gpt-6-luna');
    await expect(order.locator('code')).toContainText('model_reasoning_effort="high"');
    await backup.selectOption('claude-haiku-5-5');
    await section.locator('#claudeEffort').selectOption('low');
    await backup.selectOption('');
    await expect(section.locator('#claudeEffort')).toBeDisabled();
    await expect(section.locator('#claudeStatus')).toContainText('O esforço anterior não está disponível');
    await expect(order.locator('[data-attempt]')).toHaveCount(1);
    await backup.selectOption('claude-haiku-5-5');
    await expect(section.locator('#claudeEffort')).toHaveValue('');
    await expect(order.locator('[data-attempt="claude"] code')).not.toContainText('--effort');
    await section.locator('#claudeEffort').selectOption('low');
    await expect(order.locator('[data-attempt]')).toHaveCount(2);
    await expect(order.locator('[data-attempt="claude"] code')).toContainText('--model claude-haiku-5-5 --effort low');
    await section.getByRole('radio', { name: /Claude Code/ }).check();
    await expect(order.locator('[data-attempt]').first()).toHaveAttribute('data-attempt', 'claude');
    await expect(section.locator('#codexEffort')).toHaveValue('high');
    await section.getByRole('switch').click();
    await expect(model).toHaveCount(0);
    await section.getByRole('switch').click();
    await expect(model).toHaveValue('gpt-6-luna');
    await section.getByRole('radio', { name: /Codex/ }).check();
    await expect(backup).toHaveValue('claude-haiku-5-5');
    await main.emulateMedia({ reducedMotion: 'reduce' });
    await main.locator('[data-language="en"]').click();
    await expect(section.getByLabel('Primary model')).toHaveValue('gpt-6-luna');
    await main.locator('.seg button:has(use[href="#i-sun"])').click();
    await section.evaluate((node) => node.scrollIntoView({ block: 'start' }));
    await main.screenshot({ path: test.info().outputPath('settings-light-en.png') });
    await main.locator('[data-language="pt-BR"]').click();
    await expect(section.getByLabel('Modelo principal')).toHaveValue('gpt-6-luna');
    await main.locator('.seg button:has(use[href="#i-moon"])').click();
    await main.setViewportSize({ width: 980, height: 820 });
    expect(await section.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
    await section.evaluate((node) => node.scrollIntoView({ block: 'start' }));
    await main.screenshot({ path: test.info().outputPath('settings-narrow.png') });
    await main.setViewportSize({ width: 1440, height: 960 });
    await section.evaluate((node) => node.scrollIntoView({ block: 'start' }));
    await main.screenshot({ path: test.info().outputPath('settings-wide.png') });
    const seconds = section.locator('#f-aiTimeoutSecs');
    for (const invalid of ['', '29', '601']) {
      await seconds.fill(invalid);
      await seconds.blur();
      await expect(seconds).toHaveAttribute('aria-invalid', 'true');
      await save.click();
      expect(saved().aiProvider).toBe('none');
    }
    await seconds.selectText();
    await seconds.evaluate((input) => {
      const data = new DataTransfer();
      data.setData('text/plain', '6.a0-01');
      input.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
    });
    await expect(seconds).toHaveValue('600');
    await seconds.fill('30');
    await seconds.blur();
    await expect(seconds).toHaveAttribute('aria-invalid', 'false');
    await seconds.fill('600');
    await save.click();
    await expect.poll(() => saved().aiProvider).toBe('codex');
    expect(saved().aiTimeoutSecs).toBe(600);
    expect(saved().aiModels).toEqual({
      codex: { model: 'gpt-6-luna', effort: 'high' },
      claude: { model: 'claude-haiku-5-5', effort: 'low' },
    });
    // Even a caller bypassing the form cannot change a hidden, ineligible pair.
    const error = await main.evaluate(async () => {
      const { invoke } = (window as unknown as {
        __TAURI_INTERNALS__: { invoke: <T>(name: string, args?: object) => Promise<T> };
      }).__TAURI_INTERNALS__;
      const { settings } = await invoke<{ settings: { aiModels: { claude: { effort: string } } } }>('get_settings');
      settings.aiModels.claude.effort = 'persistent';
      const draft = { ...settings, aiProvider: 'none', aiFallback: false, aiTimeoutSecs: 120 };
      return invoke('save_settings', { draft }).then(() => null, (reason) => reason);
    });
    expect(error).toMatchObject({ fields: [{ field: 'claudeModel' }] });
    expect(saved().aiProvider).toBe('codex');
    expect(saved().aiTimeoutSecs).toBe(600);
    expect(saved().aiModels.claude.effort).toBe('low');
    await main.getByRole('button', { name: 'Voltar aos padrões' }).click();
    await expect(model).toHaveValue('');
    await expect(seconds).toHaveValue('120');
    await main.locator('[data-aioson-id="link-pressure-settings"]').click();
    await expect(main.locator('[data-aioson-id="ai-advisor-help"]')).toContainText('Codex, depois Claude Code, depois só regras');
    await navLink(main, 'Configurações').click();
    await expect(model).toHaveValue('gpt-6-luna');
    await section.getByRole('radio', { name: /Sem IA/ }).check();
    await save.click();
    await expect.poll(() => saved().aiProvider).toBe('none');
    const dir = app.dataDir;
    await killApp(app);
    app = await launchApp(undefined, {}, freshWebView(), dir);
    main = await app.page('/');
    await navLink(main, 'Configurações').click();
    await expect(main.locator('[data-aioson-id="refresh-models"]')).toBeDisabled();
    await main.getByRole('radio', { name: /Codex/ }).check();
    for (const provider of ['codex', 'claude']) {
      await expect(main.locator('[data-catalog="' + provider + '"]')).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
    }
    await expect(main.locator('#codexModel')).toHaveValue('gpt-6-luna');
    await expect(main.locator('#claudeModel')).toHaveValue('claude-haiku-5-5');
    await expect(main.locator('#codexEffort')).toHaveValue('high');
    await expect(main.locator('#claudeEffort')).toHaveValue('low');
    await expect(main.locator('#f-aiTimeoutSecs')).toHaveValue('600');
    expect(saved().aiProvider).toBe('none');
  } finally {
    await stopApp(app);
  }
});

// Keep analysis smokes offline. Only the catalog tests above use installed CLIs.
// No Play descendants are eligible for any ladder action in these instances.
function offlineEnvironment() {
  const webview = freshWebView();
  const home = test.info().outputPath('Users', 'dev');
  const local = join(home, 'AppData', 'Local');
  const roaming = join(home, 'AppData', 'Roaming');
  const root = process.env.SystemRoot ?? 'C:\\Windows';
  for (const folder of [local, roaming]) mkdirSync(folder, { recursive: true });
  return {
    ...webview, USERPROFILE: home, LOCALAPPDATA: local, APPDATA: roaming,
    AIOSON_OS_MONITOR_AGENT_HOME: home, npm_config_cache: join(local, 'npm-cache'),
    PIP_CACHE_DIR: join(local, 'pip'), NUGET_PACKAGES: join(home, '.nuget', 'packages'),
    PATH: `${root}\\System32;${root}`, CARGO_HOME: join(home, 'cargo'), RUSTUP_HOME: join(home, 'rustup'),
    CLAUDE_CONFIG_DIR: join(home, 'claude'), CODEX_HOME: join(home, 'codex'),
    PLAYWRIGHT_BROWSERS_PATH: join(home, 'browsers'),
  };
}

const offlineChoices = {
  aiProvider: 'codex', aiFallback: true, warningGb: 2, criticalGb: 1, startWithWindows: false,
  aiModels: { codex: { model: 'gpt-6-luna', effort: 'high' }, claude: { model: null, effort: null } },
};

function recordedProviders(dataDir: string) {
  const path = join(dataDir, 'audit.jsonl');
  if (!existsSync(path)) return [];
  return readFileSync(path, 'utf8').trim().split(/\r?\n/).filter(Boolean)
    .map((row) => JSON.parse(row)).filter((row) => row.kind === 'ai-review').map((row) => row.provider);
}

test('AC-MS-10 AC-MS-11 AC-MS-12 AC-MS-14 AC-MS-16 disk retry uses the newly saved order and explains local rules', async () => {
  test.setTimeout(260_000);
  const fixture = test.info().outputPath('synthetic-project');
  const modules = join(fixture, 'node_modules', 'example');
  mkdirSync(modules, { recursive: true });
  const manifest = join(fixture, 'package.json');
  writeFileSync(manifest, '{"name":"synthetic"}');
  writeFileSync(join(modules, 'index.js'), 'export {};');
  const old = new Date(Date.now() - 45 * 86_400_000);
  utimesSync(manifest, old, old);
  const quarantineDir = isolatedQuarantine();
  const app = await launchApp(
    { ...offlineChoices, scanRoots: [fixture], quarantineDir },
    { 'pressure.json': JSON.stringify({ autoClean: false, aiAdvisor: false, preventiveBrake: false }) },
    offlineEnvironment(),
  );
  try {
    const main = await app.page('/');
    await main.locator('[data-aioson-id="topbar"]').getByRole('button', { name: 'Analisar agora' }).click();
    const banner = main.locator('[data-aioson-id="ai-unavailable"]');
    await expect(banner).toBeVisible({ timeout: 170_000 });
    await expect(banner).toContainText('O Codex não está instalado e a reserva exige escolher um modelo do Claude Code.');
    await expect(main.locator('[data-aioson-id="ai-meta"]')).toContainText('só regras');
    const checkFixture = () => main.evaluate(async (root) => {
      const { invoke } = (window as unknown as {
        __TAURI_INTERNALS__: { invoke: (name: string) => Promise<{ report: { candidates: { path: string }[] } }> };
      }).__TAURI_INTERNALS__;
      const { report } = await invoke('get_scan_snapshot');
      return report.candidates.some((candidate) => candidate.path.startsWith(root));
    }, fixture);
    expect(await checkFixture()).toBe(true);
    expect(recordedProviders(app.dataDir)).toEqual(['codex']);
    await navLink(main, 'Configurações').click();
    await main.locator('#codexModel').selectOption('');
    await expect(main.locator('[data-attempt]')).toHaveCount(2);
    await main.locator('[data-aioson-id="action-save-settings"]').click();
    await expect.poll(() => JSON.parse(readFileSync(join(app.dataDir, 'settings.json'), 'utf8')).aiModels.codex.model).toBeNull();
    expect(recordedProviders(app.dataDir)).toEqual(['codex']);
    await navLink(main, 'Revisão').click();
    await banner.getByRole('button', { name: 'Tentar de novo' }).click();
    await expect(banner).toContainText('O Codex não está instalado e o Claude Code não está instalado.');
    expect(recordedProviders(app.dataDir)).toEqual(['codex', 'codex', 'claude']);
    expect(await checkFixture()).toBe(true);
    await main.setViewportSize({ width: 720, height: 800 });
    const result = main.locator('[data-aioson-id="ai-meta"]');
    await expect(result).toBeVisible();
    await expect(result).toHaveText('IA indisponível · só regras');
    expect(await result.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
    await expect(banner).toBeVisible();
  } finally {
    await stopApp(app);
  }
});

test('AC-MS-11 AC-MS-13 AC-MS-15 AC-MS-16 pressure explains why only rules ran, without adding load', async () => {
  // Use the existing reading only. Never allocate memory or create work to reach a threshold.
  test.skip(100 * (1 - freemem() / totalmem()) < 53, 'Windows RAM reading below 53%. Never create artificial load to reach the threshold.');
  test.setTimeout(115_000);
  const config = { attentionPct: 50, criticalPct: 51, emergencyPct: 99, autoClean: false, aiAdvisor: true, preventiveBrake: false };
  const app = await launchApp(
    { ...offlineChoices, scanRoots: [], quarantineDir: isolatedQuarantine() },
    { 'pressure.json': JSON.stringify(config) },
    offlineEnvironment(),
  );
  try {
    const main = await app.page('/');
    await navLink(main, 'Saúde').click();
    type Snapshot = { view: {
      trees: unknown[]; sample: { memoryPct: number }; memoryState: string; episodeStartedAtMs: number | null;
      advisor: { status: string; atMs: number | null };
    } | null };
    const snapshot = () => invokeIn<Snapshot>(main, 'get_pressure_snapshot');
    await expect.poll(async () => (await snapshot()).view?.trees.length).toBe(0);
    await expect.poll(async () => (await snapshot()).view?.memoryState).toBe('critical');
    // Keep the isolated monitor within its five-point hysteresis band. The
    // 30-second timer still runs in real time, with no load or managed tasks.
    const first = (await snapshot()).view!;
    expect(first.episodeStartedAtMs).not.toBeNull();
    const criticalPct = Math.min(98, Math.ceil(first.sample.memoryPct) + 2);
    await main.evaluate(async (criticalPct) => {
      const { invoke } = (window as unknown as {
        __TAURI_INTERNALS__: { invoke: (name: string, args?: object) => Promise<{ config: object }> };
      }).__TAURI_INTERNALS__;
      const { config } = await invoke('get_pressure_settings');
      await invoke('save_pressure_settings', { draft: { ...config, criticalPct } });
    }, criticalPct);
    const label = main.locator('[data-aioson-id="advisor-label"]');
    const text = main.locator('[data-aioson-id="advisor-text"]');
    await expect(text).toContainText('O Codex não está instalado e a reserva exige escolher um modelo do Claude Code.', { timeout: 55_000 });
    await expect(label).toHaveText('só regras');
    const view = (await snapshot()).view;
    expect(view?.advisor.status).toBe('unavailable');
    expect(view!.episodeStartedAtMs).toBe(first.episodeStartedAtMs);
    expect(view!.advisor.atMs! - view!.episodeStartedAtMs!).toBeGreaterThanOrEqual(30_000);
    expect(view?.trees).toHaveLength(0);
    expect(recordedProviders(app.dataDir)).toEqual([]);
  } finally {
    await stopApp(app);
  }
});
