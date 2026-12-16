import { expect, test } from '@playwright/test';
import { spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { rm } from 'node:fs/promises';
import { freemem, tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import type { PressureView, RecoveryPoint } from '../../src/lib/pressure';
import { invokeIn, launchApp, navLink, stopApp, killApp, type RunningApp } from './release-app';

const settings = { scanRoots: [], warningGb: 2, criticalGb: 1, aiProvider: 'none' };
const profiles: string[] = [];

function environment(root = 4294967295) {
  const profile = mkdtempSync(join(tmpdir(), 'monitor-recovery-'));
  profiles.push(profile);
  return { WEBVIEW2_USER_DATA_FOLDER: profile, AIOSON_OS_MONITOR_PLAY_ROOT_PID: String(root) };
}

test.afterEach(async () => {
  for (const folder of profiles.splice(0)) {
    await rm(folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  }
});

async function health(app: RunningApp) {
  const page = await app.page('/');
  await navLink(page, 'Saúde').click();
  await expect(page.locator('[data-aioson-id="pressure-ruler"]')).toBeVisible();
  await expect(page.locator('[data-aioson-id="inspect-pressure"]')).toBeVisible();
  const fonts = await page.evaluate(async () => {
    await document.fonts.ready;
    return Array.from(document.fonts).filter(font => font.status === 'loaded').map(font => font.family.toLowerCase()).join(' ');
  });
  expect(fonts).toContain('inter');
  expect(fonts).toContain('jetbrains mono');
  return page;
}

test('RG-boot AC-SR-04 AC-SR-05 cancels then saves independently across restart without AI', async () => {
  const file = 'pressure.json';
  let app = await launchApp(settings, { [file]: JSON.stringify({ preventiveBrake: false, autoClean: false }) }, environment());
  try {
    const page = await health(app);
    const toggle = page.locator('[data-aioson-id="pause-policy"]');
    await expect(toggle).toHaveText('Retomar alívio preventivo');
    await toggle.click();
    await page.getByRole('button', { name: 'Cancelar', exact: true }).click();
    expect(JSON.parse(readFileSync(join(app.dataDir, file), 'utf8')).extraRelief).toBeUndefined();
    await toggle.click();
    await page.getByRole('button', { name: 'Retomar', exact: true }).click();
    await expect(toggle).toHaveText('Pausar alívio preventivo');
    expect(JSON.parse(readFileSync(join(app.dataDir, file), 'utf8'))).toMatchObject({ preventiveBrake: false, extraRelief: true });
    await killApp(app);
    app = await launchApp(undefined, {}, environment(), app.dataDir);
    const reopened = await health(app);
    const pause = reopened.locator('[data-aioson-id="pause-policy"]');
    await expect(pause).toHaveText('Pausar alívio preventivo');
    await pause.click();
    await reopened.getByRole('button', { name: 'Pausar', exact: true }).click();
    await expect(pause).toHaveText('Retomar alívio preventivo');
  } finally {
    await stopApp(app);
  }
});

// Actual Pillow resize workload. Both arms retain the same live thumbnail and the same pool.
// Only this child tree is eligible for the release binary's normal process controls.
const worker = `
import contextlib, hashlib, json, os, sys
from PIL import Image, __version__
from integrations.pillow_idle import offer_idle_cache
Image.core.set_blocks_max(128)
source = Image.new("RGB", (20480, 20480), "navy")
source.paste("gold", (0, 0, 10240, 10240))
thumb = source.resize((256, 256))
source.close()
def report():
    print(json.dumps([os.getpid(), __version__, Image.core.get_stats()["blocks_cached"], hashlib.sha256(thumb.tobytes()).hexdigest()]), flush=True)
with offer_idle_cache() if sys.argv[1] == "yes" else contextlib.nullcontext():
    report()
    input()
report()
assert thumb.resize((64,64)).getpixel((1,1)) == (255,215,0)
print("resized",flush=True)
`;

async function measure(cooperative: boolean) {
  expect(freemem()).toBeGreaterThan(8 * 2 ** 30);
  const root = spawn(process.execPath, ['-e',
    "const job = require('node:child_process').spawn('python', ['-B','-u','-c', ...process.argv.slice(1)], {stdio:'inherit',windowsHide:true}); job.on('exit', code=>process.exitCode=code)",
    worker, cooperative ? 'yes' : 'no'], { windowsHide: true, stdio: ['pipe', 'pipe', 'inherit'] });
  const lines = createInterface({ input: root.stdout })[Symbol.asyncIterator]();
  async function nextLine() {
    const line = await lines.next();
    if (line.done) throw new Error('Pillow worker exited before reporting its image state');
    return line.value;
  }
  let app: RunningApp | undefined;
  try {
    const [pid, version, blocks, hash] = JSON.parse(await nextLine());
    expect(version).toBe('12.3.0');
    expect(blocks).toBeGreaterThan(0);
    expect(root.pid).toBeTruthy();
    app = await launchApp(settings, { 'pressure.json': JSON.stringify({
      attentionPct: 50, criticalPct: 51, emergencyPct: 99, preventiveBrake: true,
      autoClean: false, aiAdvisor: false,
    }) }, environment(root.pid));
    const page = await health(app);
    const read = async () => (await invokeIn<{view: PressureView}>(page, 'get_pressure_snapshot')).view;
    await expect.poll(async () => (await read()).recovery?.episode?.attempts.length, { timeout: 15000 }).toBe(1);
    const first = await read();
    const tree = first.trees.find((t) => t.rootPid === pid);
    expect(tree?.brake).toBe('brake');
    console.log({ cooperative, version, pid, tree: tree?.id, blocks, hash, trigger: first.recovery?.episode?.trigger });
    await navLink(page, 'Painel').click();
    await expect.poll(async () => (await read()).recovery?.episode?.attempts[0]?.finished,
      { timeout: 75000, intervals: [2000] }).toBe(true);
    await navLink(page, 'Saúde').click();
    const episode = (await read()).recovery!.episode!;
    const [attempt] = episode.attempts;
    console.log(JSON.stringify(episode));
    const evidence = test.info().outputPath(cooperative ? 'release.json' : 'control.json');
    writeFileSync(evidence, JSON.stringify({ version, pid, tree: tree?.id, hash, blocks, episode }, null, 2));
    expect(episode.attempts).toHaveLength(1);
    expect(attempt.action).toBe(cooperative ? 'returned' : 'unsupported');
    expect(attempt.after!.atMs - attempt.before.atMs).toBeGreaterThanOrEqual(59900);
    const panel = page.locator('[data-aioson-id="inspect-pressure"]');
    await expect(panel).toContainText(cooperative ? 'confirmou o descarte' : 'cache ocioso compatível');
    await expect(panel).toContainText('Após 60 s');
    expect(await panel.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    await panel.screenshot({ path: test.info().outputPath(cooperative ? 'release.png' : 'control.png') });
    root.stdin.end('\n');
    const result = JSON.parse(await nextLine());
    console.log('same job after 60 seconds', result);
    expect(result).toEqual([pid, version, cooperative ? 0 : blocks, hash]);
    expect(await nextLine()).toBe('resized');
    writeFileSync(evidence, JSON.stringify({ version, pid, tree: tree?.id, brake: tree?.brake, hash, blocks, episode, result, resized: true }, null, 2));
    const free = (p: RecoveryPoint) => p.sample.totalPhysBytes - p.sample.usedPhysBytes;
    return [free(attempt.first!) - free(attempt.before), free(attempt.after!) - free(attempt.before)];
  } finally {
    if (!root.stdin.writableEnded) root.stdin.end('\n');
    if (app) await stopApp(app);
  }
}

test('AC-SR-02 AC-SR-03 AC-SR-06 AC-SR-07 cooperative cache release beats control twice in the same live job', async () => {
  test.setTimeout(240000);
  const control = await measure(false);
  const released = await measure(true);
  console.log('available RAM deltas in bytes', { control, released });
  for (const i of [0, 1]) expect(released[i]).toBeGreaterThan(Math.max(0, control[i]));
});
