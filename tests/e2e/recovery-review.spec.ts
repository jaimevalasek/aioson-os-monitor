import { test, expect, type Page } from '@playwright/test';
import { spawn, type ChildProcess } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import type { BatchView, QuarantineView } from '../../src/lib/api';
import { invokeIn, launchApp, navLink, scanProfile, stopApp } from './release-app';

function sample(path: string, content: string) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, content);
  return path;
}

function profile() {
  const root = mkdtempSync(join(tmpdir(), 'monitor-review-'));
  const quarantineDir = mkdtempSync(join(process.env.MONITOR_TEST_QUARANTINE_ROOT ?? 'D:\\', 'monitor-review-'));
  const env = { ...scanProfile(root), WEBVIEW2_USER_DATA_FOLDER: join(root, 'webview') };
  const projects = join(root, 'dev');
  const settings = { quarantineDir, scanRoots: [projects], aiProvider: 'none', warningGb: 2, criticalGb: 1 };
  const cleanup = async () => {
    for (const folder of [root, quarantineDir]) {
      await rm(folder, { recursive: true, force: true, maxRetries: 12, retryDelay: 200 });
    }
  };
  return { settings, env, projects, cleanup };
}

function control(page: Page, id: string) {
  return page.locator('[data-aioson-id="' + id + '"]');
}

async function captureConfirmation(page: Page, theme: 'dark' | 'light') {
  await expect(page.locator('html')).toHaveAttribute('data-theme', theme);
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  await page.evaluate(() => document.fonts.ready.then(() => undefined));
  const fonts = await page.evaluate(() => [...document.fonts].filter(font => font.status === 'loaded').map(font => font.family));
  expect(fonts).toContain('Inter Variable');
  expect(fonts).toContain('JetBrains Mono Variable');
  expect(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  expect(await control(page, 'summary-items').evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  await dialog.screenshot({ path: test.info().outputPath('confirm-' + theme + '.png') });
}

async function review(page: Page, targets: string[], en = false) {
  await control(page, 'widget-attention').getByRole('button', { name: en ? 'Analyze now' : 'Analisar agora' }).click();
  await expect(control(page, 'review-list')).toBeVisible({ timeout: 120_000 });
  await page.getByRole('button', { name: en ? 'Unselect all' : 'Desmarcar tudo' }).filter({ visible: true }).first().click();
  for (const target of targets) {
    await page.getByRole('checkbox', { name: (en ? 'Select ' : 'Marcar ') + target, exact: true }).click();
  }
  await expect(control(page, 'selection-total')).toContainText(targets.length + (en ? ' items' : ' itens'));
}

async function manualGuide(page: Page) {
  await control(page, 'open-monitor').click();
  const panel = control(page, 'ask-monitor');
  await expect(panel).toContainText('IA desligada');
  await panel.getByRole('button', { name: 'Ocultar guia' }).click();
  await panel.getByRole('button', { name: 'Abrir guia' }).click();
  await expect(panel).toContainText('Só você confirma o lote');
  await panel.getByRole('textbox').fill('sim');
  await panel.getByRole('textbox').press('Enter');
  await expect(panel.getByRole('button', { name: 'Enviar', exact: true })).toBeDisabled();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(await invokeIn(page, 'get_history')).toEqual([]);
}

async function restore(page: Page, folder: string, id: string) {
  const path = join(folder, 'original.txt');
  const restore = control(page, 'restore-' + id);
  await restore.click();
  await expect(control(page, 'restore-modal')).toContainText(folder);
  await page.keyboard.press('Escape');
  await expect(restore).toBeFocused();
  expect(existsSync(path)).toBe(false);
  sample(path, 'new content');
  await restore.click();
  await control(page, 'confirm-run').click();
  await expect(control(page, 'conflicts-' + id)).toContainText(path);
  expect(readFileSync(path, 'utf8')).toBe('new content');
  const records = await invokeIn<QuarantineView>(page, 'get_quarantine');
  expect(records.items.map(copy => copy.id)).toEqual([id]);
  renameSync(path, path + '.saved');
  await restore.click();
  await control(page, 'confirm-run').click();
  await expect(restore).toHaveCount(0);
  expect(readFileSync(path, 'utf8')).toBe('original');
  expect(readFileSync(path + '.saved', 'utf8')).toBe('new content');
  await navLink(page, 'Histórico').click();
  await page.locator('.row-toggle').click();
  await expect(page.locator('[data-aioson-id^="copy-"]')).toHaveCount(0);
}

test('AC-SR-27 AC-SR-28 AC-SR-29 AC-SR-30 manual batch preserves changes and restores only its pending copy', async () => {
  test.setTimeout(180_000);
  const { settings, env, projects, cleanup } = profile();
  const direct = join(projects, 'first', 'node_modules');
  const changed = join(projects, 'second', 'node_modules');
  for (const dir of [direct, changed]) {
    sample(join(dirname(dir), 'package.json'), '{}');
    sample(join(dir, 'x.js'), 'module');
  }
  // A project-local stray path is independent of other Rustup installs running on the host.
  const held = join(projects, 'third-' + 'a'.repeat(52), 'Program Files');
  sample(join(dirname(held), 'package.json'), '{}');
  sample(join(held, 'original.txt'), 'original');
  const app = await launchApp(settings, {}, env);
  try {
    const page = await app.page('/');
    await page.setViewportSize({ width: 980, height: 800 });
    const targets = [direct, changed, held];
    await review(page, targets);
    await manualGuide(page);
    const gate = control(page, 'action-review-confirm');
    await gate.click();
    await expect(page.getByRole('dialog')).toContainText(settings.quarantineDir);
    await expect(page.getByRole('dialog')).toContainText('Restaurável por 7 dias');
    await expect(page.getByRole('dialog')).toContainText('Não dá para desfazer');
    await expect(control(page, 'confirm-cancel')).toBeFocused();
    await captureConfirmation(page, 'dark');
    await page.keyboard.press('Escape');
    await expect(gate).toBeFocused();
    expect(targets.every(path => existsSync(path))).toBe(true);
    expect(await invokeIn(page, 'get_history')).toEqual([]);
    await page.setViewportSize({ width: 1460, height: 920 });
    await gate.click();
    const lines = control(page, 'summary-items').locator('li');
    await expect(lines).toHaveCount(3);
    for (const target of targets) await expect(lines.filter({ hasText: target })).toHaveCount(1);
    await expect(lines.filter({ hasText: held })).toHaveAttribute('data-action', 'quarantine');
    sample(join(changed, 'new.js'), 'keep');
    await control(page, 'confirm-run').evaluate(button => {
      (button as HTMLButtonElement).click();
      (button as HTMLButtonElement).click();
    });
    await expect(control(page, 'batch-result')).toBeVisible();
    const history = await invokeIn<BatchView[]>(page, 'get_history');
    expect(history).toHaveLength(1);
    const [batch] = history;
    expect(batch.items.find(item => item.path === changed)?.status).toBe('skipped');
    expect(readFileSync(join(changed, 'new.js'), 'utf8')).toBe('keep');
    expect(existsSync(direct)).toBe(false);
    expect(existsSync(held)).toBe(false);
    expect(batch.quarantinedBytes).toBe(8);
    expect(batch.freeBeforeBytes).not.toBeNull();
    expect(batch.freeAfterBytes).not.toBeNull();
    const delta = batch.freeAfterBytes! - batch.freeBeforeBytes!;
    const displayed = await control(page, 'batch-freed').innerText();
    expect(displayed).toMatch(delta < 0 ? /^−/ : delta > 0 ? /^\+/ : /^0 MB$/);
    const readings = await control(page, 'batch-readings').innerText();
    await page.screenshot({ path: test.info().outputPath('batch.png') });
    await navLink(page, 'Histórico').click();
    await page.locator('.row-toggle').click();
    await expect(control(page, 'hist-' + batch.id)).toContainText(displayed);
    await expect(control(page, 'hist-readings')).toHaveText(readings);
    const copies = await invokeIn<QuarantineView>(page, 'get_quarantine');
    expect(copies.items).toHaveLength(1);
    const [copy] = copies.items;
    expect(copy).toMatchObject({ path: held, sizeBytes: 8, batchId: batch.id });
    await expect(page.locator('[data-aioson-id^="copy-"]')).toHaveCount(1);
    await page.screenshot({ path: test.info().outputPath('history.png') });
    await control(page, 'copy-' + copy.id).click();
    await restore(page, held, copy.id);
  } finally {
    await stopApp(app);
    await cleanup();
  }
});

test('AC-SR-27 AC-SR-28 unavailable AI leaves confirmation manual and an active project is skipped', async () => {
  test.setTimeout(180_000);
  const { settings, env, projects, cleanup } = profile();
  const active = join(projects, 'app', 'node_modules');
  const idle = join(projects, 'app-old', 'node_modules');
  for (const dir of [active, idle]) {
    sample(join(dirname(dir), 'package.json'), '{}');
    sample(join(dir, 'x.js'), 'module');
  }
  const system = process.env.SystemRoot ?? 'C:\\Windows';
  const app = await launchApp(
    { ...settings, language: 'en', theme: 'light', aiProvider: 'codex', aiFallback: false },
    {}, { ...env, PATH: join(system, 'System32') + ';' + system },
  );
  let worker: ChildProcess | undefined;
  try {
    const page = await app.page('/');
    await review(page, [active, idle], true);
    await control(page, 'open-monitor').click();
    const panel = control(page, 'ask-monitor');
    await panel.getByRole('textbox').fill('sim');
    await panel.getByRole('textbox').press('Enter');
    await expect(panel.getByRole('button', { name: 'Retry' })).toBeEnabled({ timeout: 30_000 });
    await expect(page.getByRole('dialog')).toHaveCount(0);
    expect(await invokeIn(page, 'get_history')).toEqual([]);
    await control(page, 'action-review-confirm').click();
    await expect(control(page, 'summary-items').locator('li')).toHaveCount(2);
    await captureConfirmation(page, 'light');
    worker = spawn(process.execPath, ['-e', 'setInterval(() => {}, 1000)', dirname(active)], {
      cwd: dirname(active), windowsHide: true, stdio: 'ignore',
    });
    await once(worker, 'spawn');
    await control(page, 'confirm-run').click();
    await expect(control(page, 'batch-result')).toBeVisible();
    const history = await invokeIn<BatchView[]>(page, 'get_history');
    expect(history).toHaveLength(1);
    expect(history[0].items.find(item => item.path === active)).toMatchObject({
      status: 'skipped', reason: expect.stringContaining('running process'),
    });
    expect(readFileSync(join(active, 'x.js'), 'utf8')).toBe('module');
    expect(existsSync(idle)).toBe(false);
  } finally {
    worker?.kill();
    await stopApp(app);
    await cleanup();
  }
});
