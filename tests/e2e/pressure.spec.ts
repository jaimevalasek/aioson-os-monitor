// Smoke de runtime da resource-pressure-guard: o binário de release (`npm run tauri build`) dirigido
// pelo CDP do WebView2. A raiz do Play é a árvore falsa de `fake-play-tree.mjs`
// (AIOSON_OS_MONITOR_PLAY_ROOT_PID): os agentes reais do dono nunca entram no teste.
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { expect, test, type Page } from '@playwright/test';
import { GIT_BASH, startFakePlayTree } from './fake-play-tree.mjs';
import { EXE, invokeIn, killApp, launchApp, navLink, stopApp, type RunningApp } from './release-app';

/** Tamanho do gravador de voo: cabeçalho de 16 bytes e 300 posições de 376 bytes. */
const RECORDER_BYTES = 16 + 300 * 376;

/** Memória pelo PowerShell, independente do app: o maior entre carga física e commit (Definições). */
function memoryPctFromPowerShell(): number {
  const script =
    '$o = Get-CimInstance Win32_OperatingSystem; ' +
    '$p = ($o.TotalVisibleMemorySize - $o.FreePhysicalMemory) / $o.TotalVisibleMemorySize * 100; ' +
    '$c = ($o.TotalVirtualMemorySize - $o.FreeVirtualMemory) / $o.TotalVirtualMemorySize * 100; ' +
    '[math]::Round([math]::Max($p, $c), 2)';
  const out = execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' });
  return Number(out.trim().replace(',', '.'));
}

/** Física e confirmada (commit) em %, separadas, pelo PowerShell: o que o Gerenciador de Tarefas mostra. */
function physicalAndCommitFromPowerShell(): { physical: number; commit: number } {
  const script =
    '$o = Get-CimInstance Win32_OperatingSystem; ' +
    '$p = ($o.TotalVisibleMemorySize - $o.FreePhysicalMemory) / $o.TotalVisibleMemorySize * 100; ' +
    '$c = ($o.TotalVirtualMemorySize - $o.FreeVirtualMemory) / $o.TotalVirtualMemorySize * 100; ' +
    '"{0}|{1}" -f [math]::Round($p, 2), [math]::Round($c, 2)';
  const [physical, commit] = execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' })
    .trim()
    .replace(/,/g, '.')
    .split('|')
    .map(Number);
  return { physical, commit };
}

/** Prioridade dos processos do Play real do dono (`aioson-play.exe`), para provar que nada mudou. */
function realPlayPriorities(): string {
  const script =
    "Get-Process -Name 'aioson-play' -ErrorAction SilentlyContinue | Sort-Object Id | ForEach-Object { \"$($_.Id):$($_.PriorityClass)\" }";
  return execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' }).trim();
}

/** EcoQoS lido de volta pelo Windows (GetProcessInformation), independente do app. */
const ECO_QOS_READER = `
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Eco {
  [StructLayout(LayoutKind.Sequential)] public struct S { public uint V; public uint C; public uint M; }
  [DllImport("kernel32", SetLastError=true)] static extern IntPtr OpenProcess(uint a, bool i, int p);
  [DllImport("kernel32")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32", SetLastError=true)] static extern bool GetProcessInformation(IntPtr h, int c, ref S s, int n);
  public static string Read(int pid) {
    IntPtr h = OpenProcess(0x1000, false, pid); var s = new S { V = 1 };
    bool ok = GetProcessInformation(h, 4, ref s, 12); CloseHandle(h);
    return ok ? (s.C + "/" + s.M) : "erro";
  }
}
'@`;

/** Prioridade (Get-Process) e EcoQoS (controle/estado) de um processo, lidos por PowerShell. */
function brakeOf(pid: number): { priority: string; ecoQos: boolean } {
  const script = `${ECO_QOS_READER}
"$((Get-Process -Id ${pid}).PriorityClass)|$([Eco]::Read(${pid}))"`;
  const out = execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' }).trim();
  const [priority, eco] = out.split('|');
  return { priority, ecoQos: eco === '1/1' };
}

/** Todas as threads do processo em `Suspended`, lido por PowerShell (independente do app). */
function isSuspended(pid: number): boolean {
  const script = `$t = (Get-Process -Id ${pid}).Threads; "$(($t | Where-Object { $_.WaitReason -eq 'Suspended' }).Count)/$($t.Count)"`;
  const [suspended, total] = execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' }).trim().split('/').map(Number);
  return total > 0 && suspended === total;
}

function isAlive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

async function expectBrake(pid: number, expected: { priority: string; ecoQos: boolean }): Promise<void> {
  await expect.poll(() => brakeOf(pid), { timeout: 10_000, intervals: [500] }).toEqual(expected);
}

/** Linhas de auditoria das ações de pressão. */
function pressureAudits(dataDir: string): Array<{ action: string; decidedBy: string; tree: string }> {
  const file = join(dataDir, 'audit.jsonl');
  if (!existsSync(file)) return [];
  return readFileSync(file, 'utf8')
    .split('\n')
    .filter((line) => line.includes('"pressure-action"'))
    .map((line) => JSON.parse(line));
}

/** A janela de aviso da emergência está visível? Lido pelo Windows (IsWindowVisible), pelo título. */
function isAlertWindowVisible(appPid: number): boolean {
  const script = `
Add-Type -TypeDefinition @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class Win {
  public delegate bool Cb(IntPtr h, IntPtr l);
  [DllImport("user32")] static extern bool EnumWindows(Cb cb, IntPtr l);
  [DllImport("user32", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  public static string Find(uint owner) {
    string found = "none";
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      var sb = new StringBuilder(256); GetWindowText(h, sb, 256);
      if (pid == owner && sb.ToString().Contains("emerg")) { found = IsWindowVisible(h) ? "visible" : "hidden"; return false; }
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
'@
[Win]::Find(${appPid})`;
  const out = execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' }).trim();
  if (out === 'none') throw new Error('a janela de aviso da emergência não existe');
  return out === 'visible';
}

/** Impressão digital de um arquivo do dono (as CLIs reais nunca mudam no teste). */
function fingerprint(path: string): string {
  return existsSync(path) ? createHash('sha256').update(readFileSync(path)).digest('hex') : 'ausente';
}

async function openHealth(main: Page): Promise<void> {
  await navLink(main, 'Saúde').click();
  await expect(main.getByRole('heading', { name: 'Saúde do PC' })).toBeVisible();
}

/** Espaço livre do C: em GB, pelo PowerShell (independente do app). */
function freeGbFromPowerShell(): number {
  const out = execFileSync('powershell', ['-NoProfile', '-Command', '(Get-PSDrive C).Free'], { encoding: 'utf8' });
  return Number(out.trim()) / 1024 ** 3;
}

const DAY_MS = 24 * 60 * 60 * 1000;

function writeFixture(path: string, content: string | number): void {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, typeof content === 'number' ? Buffer.alloc(content, 1) : content);
}

/** Datas de modificação de uma árvore N dias atrás (pastas depois do conteúdo). */
function ageTree(path: string, days: number): void {
  const when = new Date(Date.now() - days * DAY_MS);
  if (statSync(path).isDirectory()) for (const name of readdirSync(path)) if (name !== '.git') ageTree(join(path, name), days);
  utimesSync(path, when, when);
}

function commitRepo(dir: string, daysAgo: number): void {
  const secs = Math.floor(Date.now() / 1000) - daysAgo * 24 * 60 * 60;
  const env = { ...process.env, GIT_AUTHOR_DATE: `${secs} +0000`, GIT_COMMITTER_DATE: `${secs} +0000` };
  const base = ['-C', dir, '-c', 'user.name=fixture', '-c', 'user.email=fixture@example.com', '-c', 'commit.gpgsign=false', '-c', 'init.defaultBranch=main'];
  for (const args of [['init', '-q'], ['add', '-A'], ['commit', '-q', '-m', 'fixture']]) execFileSync('git', [...base, ...args], { env, stdio: 'ignore' });
}

/**
 * Sandbox da limpeza automática, no C: e fora do AppData (RULE-14): `dev\` é a raiz de varredura,
 * com um projeto Node inativo (`idle`) e um projeto Rust inativo (`played`) onde a árvore falsa do
 * Play trabalha; `Users\dev\` faz as vezes das pastas do usuário, para a varredura nunca ver o
 * temp e os caches reais desta máquina.
 */
function autoCleanSandbox(name: string) {
  const base = resolve('test-results', `e2e-${name}-${Date.now()}`);
  // O `fake-build` sem extensão roda como CommonJS (o package.json do repositório é ESM); fica
  // acima da raiz de varredura, fora da análise.
  writeFixture(join(base, 'package.json'), '{"type":"commonjs"}');
  const root = join(base, 'dev');
  const idle = join(root, 'idle');
  writeFixture(join(idle, 'package.json'), '{}');
  writeFixture(join(idle, 'src', 'index.ts'), 'export {};');
  writeFixture(join(idle, 'node_modules', 'a', 'index.js'), 1024 * 1024);
  commitRepo(idle, 40);
  ageTree(join(idle, 'src'), 40);
  ageTree(join(idle, 'package.json'), 40);
  const played = join(root, 'played');
  writeFixture(join(played, 'Cargo.toml'), '[package]');
  writeFixture(join(played, 'src', 'main.rs'), 'fn main() {}');
  writeFixture(join(played, 'target', 'CACHEDIR.TAG'), 'Signature: 8a477f597d28d172789f06886806bc55');
  writeFixture(join(played, 'target', 'debug', 'app.exe'), 2 * 1024 * 1024);
  ageTree(played, 40);
  const user = join(base, 'Users', 'dev');
  const local = join(user, 'AppData', 'Local');
  for (const dir of [local, join(user, 'AppData', 'Roaming')]) mkdirSync(dir, { recursive: true });
  const env = {
    USERPROFILE: user,
    LOCALAPPDATA: local,
    APPDATA: join(user, 'AppData', 'Roaming'),
    CARGO_HOME: join(user, '.cargo'),
    RUSTUP_HOME: join(user, '.rustup'),
    CODEX_HOME: join(user, '.codex'),
    CLAUDE_CONFIG_DIR: join(user, '.claude'),
    PLAYWRIGHT_BROWSERS_PATH: join(local, 'ms-playwright'),
    AIOSON_OS_MONITOR_AGENT_HOME: user,
    // Caches que as regras estendidas leem do ambiente: o `npm run e2e` exporta o
    // `npm_config_cache` real, e sem isto o app veria o cache do npm desta máquina.
    npm_config_cache: join(local, 'npm-cache'),
    YARN_CACHE_FOLDER: join(local, 'Yarn', 'Cache'),
    PIP_CACHE_DIR: join(local, 'pip', 'Cache'),
    UV_CACHE_DIR: join(local, 'uv', 'cache'),
    NUGET_PACKAGES: join(user, '.nuget', 'packages'),
    NUGET_HTTP_CACHE_PATH: join(local, 'NuGet', 'v3-cache'),
    GOCACHE: join(local, 'go-build'),
    GOMODCACHE: join(user, 'go', 'pkg', 'mod'),
    GOPATH: join(user, 'go'),
    COMPOSER_CACHE_DIR: join(local, 'Composer'),
    HF_HOME: join(user, '.cache', 'huggingface'),
  };
  return { base, root, idleModules: join(idle, 'node_modules'), played, playedTarget: join(played, 'target'), env };
}

/** Textos das notificações do Windows mostradas depois de `sinceMs` (wpndatabase.db, só leitura). */
function toastsSince(sinceMs: number): string[] {
  const file = join(process.env.LOCALAPPDATA ?? '', 'Microsoft', 'Windows', 'Notifications', 'wpndatabase.db');
  if (!existsSync(file)) return [];
  const db = new DatabaseSync(file, { readOnly: true });
  try {
    const since = (BigInt(sinceMs) + 11_644_473_600_000n) * 10_000n;
    const query = db.prepare('SELECT Payload FROM Notification WHERE ArrivalTime > ?');
    query.setReadBigInts(true);
    return query.all(since).map((row) => Buffer.from(row.Payload as Uint8Array).toString('utf8'));
  } finally {
    db.close();
  }
}

interface HistoryBatch {
  id: string;
  origin?: string;
  status: string;
  freedBytes: number;
  items: Array<{ path: string; status: string; rule: string }>;
}

interface Snapshot {
  view: { readAtMs: number; sample: { memoryPct: number } | null; trees: Array<{ label: string; rootPid: number; origin: string | null }> } | null;
  history: unknown[];
}

test.describe('Aioson OS Monitor pressure guard', () => {
  test('RG-boot boots the release binary and "Saúde" shows the first memory and CPU reading', async () => {
    const app = await launchApp();
    try {
      const main = await app.page('/');
      await openHealth(main);
      const memory = main.getByRole('meter', { name: /^Memória em \d+%$/ });
      await expect(memory).toBeVisible({ timeout: 10_000 });
      await expect(main.getByRole('meter', { name: /^CPU em \d+%$/ })).toBeVisible();
    } finally {
      await stopApp(app);
    }
  });

  test('phase 1 AC-PG-01 AC-PG-05 AC-PG-06 AC-PG-09 AC-PG-31 AC-PG-32 AC-PG-48 the fake Play tree reads as "cargo fake-build" with its session, redacted, with real memory', async () => {
    const secret = 'SECRET-TOKEN-0123456789';
    const playBefore = realPlayPriorities();
    const fake = await startFakePlayTree({ secret });
    const app = await launchApp(undefined, {}, { AIOSON_OS_MONITOR_PLAY_ROOT_PID: String(fake.rootPid) });
    try {
      const main = await app.page('/');

      // AC-PG-31: a faixa do Painel mostra a pressão e leva à Saúde.
      const strip = main.locator('[data-aioson-id="pressure-strip"]');
      await expect(strip).toHaveAttribute('data-state', 'ready', { timeout: 10_000 });
      await expect(strip).toContainText(/memória\s*\d+%/);
      await expect(strip).toContainText('nada freado · modo ausente desligado');
      await expect(strip.locator('[data-aioson-id="strip-memory-source"]')).toHaveText(/^(física|confirmada) \((física|confirmada) \d+%\)$/);
      await strip.click();
      await expect(main.getByRole('heading', { name: 'Saúde do PC' })).toBeVisible();

      // AC-PG-05 / AC-PG-06: a árvore falsa aparece como trabalho do Play, com a sessão de origem.
      const row = main.locator('tr[data-kind="work"]', { hasText: 'cargo fake-build' });
      await expect(row).toBeVisible({ timeout: 15_000 });
      await expect(row).toContainText('fake-proj');
      await row.getByRole('button', { name: 'Detalhes de cargo fake-build em fake-proj' }).click();
      const command = main.locator('[data-aioson-id="tree-command"]');
      await expect(command).toContainText('fake-build --token=•••');
      // AC-PG-09: o segredo não chega à tela.
      await expect(command).not.toContainText(secret);
      expect(await main.content()).not.toContain(secret);
      await expect(main.locator('[data-aioson-id="tree-origin"]')).toHaveText('claude · sessão do fake-proj');
      // A CLI de agente é uma árvore própria e protegida; a raiz falsa é "o próprio Play".
      await expect(main.locator('tr[data-kind="agent"]', { hasText: 'claude' })).toContainText('protegido');
      await expect(main.locator('tr[data-kind="play"]', { hasText: 'AIOSON Play' })).toBeVisible();
      await expect(main.locator('[data-aioson-id="outside-play"]')).toContainText('fora do Play · só informação');

      // AC-PG-01 / AC-PG-32: a memória da régua bate com o PowerShell (até 2 pontos).
      const meter = main.getByRole('meter', { name: /^Memória em \d+%$/ });
      const before = memoryPctFromPowerShell();
      const shown = Number(await meter.getAttribute('aria-valuenow'));
      const after = memoryPctFromPowerShell();
      expect(shown).toBeGreaterThanOrEqual(Math.min(before, after) - 2);
      expect(shown).toBeLessThanOrEqual(Math.max(before, after) + 2);

      // QA-F1 (AC-PG-31, AC-PG-32): a tela diz se a memória % é a física ou a confirmada e mostra a
      // outra, como o Gerenciador de Tarefas (Processos = física; Desempenho = confirmada).
      // Os dois números do app batem com o Windows (até 2 pontos), cada um por si.
      const winBefore = physicalAndCommitFromPowerShell();
      const reading = (await invokeIn<{ view: { sample: { physicalPct: number; commitPct: number } } }>(main, 'get_pressure_snapshot')).view.sample;
      const winAfter = physicalAndCommitFromPowerShell();
      for (const key of ['physical', 'commit'] as const) {
        const app = key === 'physical' ? reading.physicalPct : reading.commitPct;
        expect(app).toBeGreaterThanOrEqual(Math.min(winBefore[key], winAfter[key]) - 2);
        expect(app).toBeLessThanOrEqual(Math.max(winBefore[key], winAfter[key]) + 2);
      }
      // O texto da régua nomeia a maior dessas leituras e mostra a outra.
      await expect
        .poll(async () => {
          const now = (await invokeIn<{ view: { sample: { physicalPct: number; commitPct: number } } }>(main, 'get_pressure_snapshot')).view.sample;
          const text = (await main.locator('[data-aioson-id="memory-source"]').textContent()) ?? '';
          const expected =
            now.commitPct > now.physicalPct
              ? `confirmada (física ${Math.round(now.physicalPct)}%)`
              : `física (confirmada ${Math.round(now.commitPct)}%)`;
          return text === expected ? 'ok' : `${text} ≠ ${expected}`;
        }, { timeout: 6_000, intervals: [300] })
        .toBe('ok');

      // AC-PG-01: o núcleo lê a cada 2 s sem depender da janela principal (pergunta pela bandeja oculta).
      const tray = await app.page('/tray');
      const first = await invokeIn<Snapshot>(tray, 'get_pressure_snapshot');
      await tray.waitForTimeout(4_500);
      const second = await invokeIn<Snapshot>(tray, 'get_pressure_snapshot');
      expect(second.view!.readAtMs - first.view!.readAtMs).toBeGreaterThanOrEqual(4_000);
      expect(second.view!.trees.map((t) => t.label)).toContain('cargo fake-build');

      // AC-PG-48: o gravador de voo está em disco e alimenta o gráfico.
      const recorderFile = join(app.dataDir, 'pressure-recorder.bin');
      expect(existsSync(recorderFile)).toBe(true);
      expect(statSync(recorderFile).size).toBe(RECORDER_BYTES);
      expect(second.history.length).toBeGreaterThanOrEqual(3);
      const points = Number(await main.locator('[data-aioson-id="flight-recorder"]').getAttribute('data-points'));
      expect(points).toBeGreaterThanOrEqual(3);
    } finally {
      await stopApp(app);
      fake.stop();
    }
    // Segurança: o Play real do dono continua com a mesma prioridade.
    expect(realPlayPriorities()).toBe(playBefore);
  });

  test('phase 2 AC-PG-10 AC-PG-11 AC-PG-12 AC-PG-17 AC-PG-18 AC-PG-50 the heaviest fake Play tree is braked with EcoQoS, "Desfazer" returns it to the preventive brake and a killed app gives the priority back on reopen', async () => {
    test.setTimeout(240_000);
    const playBefore = realPlayPriorities();
    // pressure.json de teste: atenção 50, crítico 55 e emergência 99 (a memória desta máquina fica acima de 55).
    const memory = memoryPctFromPowerShell();
    expect(memory, 'the machine must be above the test critical threshold of 55%').toBeGreaterThan(57);
    const fake = await startFakePlayTree({ secret: 'SECRET-PHASE-2' });
    const testConfig = JSON.stringify({ attentionPct: 50, criticalPct: 55, emergencyPct: 99 });
    let app: RunningApp | null = null;
    try {
      execFileSync('powershell', ['-NoProfile', '-Command', `(Get-Process -Id ${fake.workPid}).PriorityClass = 'Normal'`]);
      expect(brakeOf(fake.workPid)).toEqual({ priority: 'Normal', ecoQos: false });
      app = await launchApp(undefined, { 'pressure.json': testConfig }, { AIOSON_OS_MONITOR_PLAY_ROOT_PID: String(fake.rootPid) });
      const dataDir = app.dataDir;
      const main = await app.page('/');
      await openHealth(main);
      const step = main.locator('[data-aioson-id="degrau-1"]');

      // AC-PG-11: no início do episódio, a árvore de trabalho mais pesada recebe abaixo do normal + EcoQoS.
      await expect(step).toContainText('aplicado', { timeout: 15_000 });
      await expect(step).toContainText('cargo fake-build · fake-proj');
      await expectBrake(fake.workPid, { priority: 'BelowNormal', ecoQos: true });
      await expect(main.locator('tr[data-kind="work"]', { hasText: 'cargo fake-build' })).toContainText('freado');

      // AC-PG-12: "Desfazer" devolve ao freio preventivo (compilador), e a escada não volta a frear sozinha.
      await step.getByRole('button', { name: 'Desfazer' }).click();
      await expect(step).toContainText('desfeito por você');
      await expectBrake(fake.workPid, { priority: 'BelowNormal', ecoQos: false });
      await main.waitForTimeout(4_500);
      expect(brakeOf(fake.workPid)).toEqual({ priority: 'BelowNormal', ecoQos: false });
      await expect(main.locator('tr[data-kind="work"]', { hasText: 'cargo fake-build' })).toContainText('freio preventivo');

      // "Frear de novo" é do dono.
      await step.getByRole('button', { name: 'Frear de novo' }).click();
      await expect(step).toContainText('Freado por você');
      await expectBrake(fake.workPid, { priority: 'BelowNormal', ecoQos: true });

      // AC-PG-18: cada ação foi para a auditoria com quem decidiu.
      await expect.poll(() => pressureAudits(dataDir).map((a) => `${a.action}:${a.decidedBy}`), { timeout: 10_000 }).toEqual(
        expect.arrayContaining(['preventiveOn:rule', 'brake:rule', 'release:owner', 'brake:owner']),
      );

      // AC-PG-50: no binário, a emergência igual ao crítico é recusada ao lado do campo.
      await main.locator('[data-aioson-id="link-pressure-settings"]').click();
      await expect(main.getByRole('heading', { name: 'Configurações de pressão' })).toBeVisible();
      const emergency = main.getByLabel('Emergência');
      await expect(emergency).toHaveValue('99');
      await emergency.fill('55');
      await emergency.blur();
      await expect(emergency).toHaveAttribute('aria-invalid', 'true');
      await expect(main.getByText('A emergência precisa ficar acima do crítico (55%).')).toBeVisible();

      // AC-PG-17: morto à força com o freio aplicado, o diário fica no disco e o freio continua.
      await killApp(app);
      app = null;
      const actions = readFileSync(join(dataDir, 'pressure-actions.jsonl'), 'utf8')
        .trim().split('\n').map(line => JSON.parse(line));
      expect(actions).toContainEqual(expect.objectContaining({
        key: expect.objectContaining({ pid: fake.workPid }), original: 'normal', level: 'brake',
      }));
      expect(brakeOf(fake.workPid)).toEqual({ priority: 'BelowNormal', ecoQos: true });

      // Reaberto (limiares altos e sem preventivo, para não frear de novo), devolve a prioridade.
      writeFileSync(join(dataDir, 'pressure.json'), JSON.stringify({ attentionPct: 97, criticalPct: 98, emergencyPct: 99, preventiveBrake: false }));
      app = await launchApp(undefined, {}, { AIOSON_OS_MONITOR_PLAY_ROOT_PID: String(fake.rootPid) }, dataDir);
      await expectBrake(fake.workPid, { priority: 'Normal', ecoQos: false });
      expect(existsSync(join(dataDir, 'pressure-actions.jsonl'))).toBe(false);
      expect(pressureAudits(dataDir).some((a) => a.action === 'restoredOnStart')).toBe(true);
    } finally {
      try {
        if (app) await stopApp(app);
      } finally {
        fake.stop();
      }
    }
    // Segurança: o Play real do dono continua com a mesma prioridade.
    expect(realPlayPriorities()).toBe(playBefore);
  });

  test('phase 3 AC-PG-13 AC-PG-16 AC-PG-17 AC-PG-18 "Pausar" suspends the newest heavy fake build only after the modal, "Retomar agora" releases it, a tree with a dead parent is killed only after "Encerrar" and a killed app resumes the pause on reopen', async () => {
    test.setTimeout(300_000);
    const playBefore = realPlayPriorities();
    const fake = await startFakePlayTree({ secret: 'SECRET-PHASE-3', builds: 2, workMb: 1100, lost: true });
    const [older, newer] = fake.workPids;
    const memory = memoryPctFromPowerShell();
    expect(memory, 'the machine must be above the test critical threshold of 55%').toBeGreaterThan(57);
    const testConfig = JSON.stringify({ attentionPct: 50, criticalPct: 55, emergencyPct: 99 });
    let app: RunningApp | null = await launchApp(undefined, { 'pressure.json': testConfig }, { AIOSON_OS_MONITOR_PLAY_ROOT_PID: String(fake.rootPid) });
    const dataDir = app.dataDir;
    try {
      const main = await app.page('/');
      await openHealth(main);
      const step = main.locator('[data-aioson-id="degrau-2"]');
      const dialog = main.getByRole('dialog');

      // AC-PG-13: dois trabalhos pesados sob pressão; a escada propõe pausar o mais novo.
      await expect(step).toContainText('pede você', { timeout: 20_000 });
      const propose = step.getByRole('button', { name: 'Pausar cargo fake-build…' });
      await propose.click();
      await expect(dialog).toContainText('Pausar cargo fake-build em fake-proj?');
      await expect(dialog).toContainText('Nesse tempo, o agente que rodou o comando vê o comando parado.');
      // "Cancelar" não pausa.
      await dialog.getByRole('button', { name: 'Cancelar' }).click();
      await expect(dialog).toBeHidden();
      await main.waitForTimeout(2_500);
      expect(isSuspended(newer)).toBe(false);

      // "Pausar" suspende o mais novo (lido por PowerShell), e só ele.
      await propose.click();
      await dialog.getByRole('button', { name: 'Pausar', exact: true }).click();
      await expect.poll(() => isSuspended(newer), { timeout: 10_000, intervals: [500] }).toBe(true);
      expect(isSuspended(older)).toBe(false);
      await expect(step).toContainText('pausado');
      await expect(step).toContainText(/Retoma em [45]:\d\d/);
      expect(existsSync(join(dataDir, 'pressure-actions.jsonl'))).toBe(true);

      // "Retomar agora" solta, e a escada não propõe de novo no episódio.
      await step.getByRole('button', { name: 'Retomar agora' }).click();
      await expect.poll(() => isSuspended(newer), { timeout: 10_000, intervals: [500] }).toBe(false);
      await expect(step).toContainText('retomado às');
      await expect(step).toContainText('Não volta a ser pausado neste episódio.');

      // AC-PG-16: "Encerrar" no detalhe de uma árvore com o pai morto, vista antes dentro do Play.
      const tray = await app.page('/tray');
      const treesNow = async () => (await invokeIn<Snapshot>(tray, 'get_pressure_snapshot')).view?.trees ?? [];
      await expect.poll(async () => (await treesNow()).some((t) => t.label === 'launcher'), { timeout: 15_000 }).toBe(true);
      fake.releaseLauncher();
      await expect
        .poll(async () => (await treesNow()).find((t) => t.rootPid === fake.lostPid)?.origin ?? null, { timeout: 15_000 })
        .toBe('terminal do Play já fechado');
      const lostRow = main.locator(`tr[data-aioson-id^="tree-${fake.lostPid}-"]`);
      await lostRow.getByRole('button', { name: 'Detalhes de vite em fake-proj' }).click();
      const actions = main.locator('[data-aioson-id="tree-actions"]');
      await actions.getByRole('button', { name: 'Encerrar…' }).click();
      await expect(dialog).toContainText('Encerrar vite em fake-proj?');
      await dialog.getByRole('button', { name: 'Cancelar' }).click();
      await main.waitForTimeout(2_500);
      expect(isAlive(fake.lostPid!)).toBe(true);
      await actions.getByRole('button', { name: 'Encerrar…' }).click();
      await dialog.getByRole('button', { name: 'Encerrar', exact: true }).click();
      await expect.poll(() => isAlive(fake.lostPid!), { timeout: 10_000, intervals: [500] }).toBe(false);
      await expect(main.locator('[data-aioson-id="toast-action"]', { hasText: /1 encerrado: .+ devolvidos\./ })).toBeVisible();

      // "Pausar…" no detalhe (o dono pode pausar de novo), e o app morre com a pausa aplicada.
      await main.locator(`tr[data-aioson-id^="tree-${newer}-"]`).getByRole('button', { name: 'Detalhes de cargo fake-build em fake-proj' }).click();
      await actions.getByRole('button', { name: 'Pausar…' }).click();
      await dialog.getByRole('button', { name: 'Pausar', exact: true }).click();
      await expect.poll(() => isSuspended(newer), { timeout: 10_000, intervals: [500] }).toBe(true);

      // AC-PG-18: cada ação foi para a auditoria com quem decidiu.
      await expect.poll(() => pressureAudits(dataDir).map((a) => `${a.action}:${a.decidedBy}`), { timeout: 10_000 }).toEqual(
        expect.arrayContaining(['pause:owner', 'resume:owner', 'kill:owner']),
      );

      // AC-PG-17: morto à força com a pausa aplicada, o diário fica no disco e o processo continua congelado.
      await killApp(app);
      app = null;
      expect(existsSync(join(dataDir, 'pressure-actions.jsonl'))).toBe(true);
      expect(isSuspended(newer)).toBe(true);

      // Reaberto (limiares altos e sem preventivo, para não agir de novo), retoma o processo.
      writeFileSync(join(dataDir, 'pressure.json'), JSON.stringify({ attentionPct: 97, criticalPct: 98, emergencyPct: 99, preventiveBrake: false }));
      app = await launchApp(undefined, {}, { AIOSON_OS_MONITOR_PLAY_ROOT_PID: String(fake.rootPid) }, dataDir);
      await expect.poll(() => isSuspended(newer), { timeout: 15_000, intervals: [500] }).toBe(false);
      expect(isAlive(newer)).toBe(true);
      expect(existsSync(join(dataDir, 'pressure-actions.jsonl'))).toBe(false);
      expect(pressureAudits(dataDir).some((a) => a.action === 'restoredOnStart')).toBe(true);
    } finally {
      if (app) await stopApp(app);
      fake.stop();
    }
    // Segurança: o Play real do dono continua com a mesma prioridade.
    expect(realPlayPriorities()).toBe(playBefore);
  });

  test('phase 4 AC-PG-20 AC-PG-21 AC-PG-22 AC-PG-24 AC-PG-26 AC-PG-27 AC-PG-28 the emergency window counts 15 s, "Cancelar" spares the growing fake build, the rearmed countdown kills it at 15 s and the installed hook tells only the fake CLI session', async () => {
    test.setTimeout(480_000);
    const playBefore = realPlayPriorities();
    const realHooks = [join(homedir(), '.claude', 'settings.json'), join(homedir(), '.codex', 'hooks.json')];
    const realBefore = realHooks.map(fingerprint);
    const agentHome = mkdtempSync(join(tmpdir(), 'aioson-os-monitor-agent-home-'));
    // Limiares relativos à memória desta máquina agora: a árvore falsa (2 GB crescendo até 3 GB)
    // passa da emergência, e sem ela a memória volta abaixo do crítico.
    const base = memoryPctFromPowerShell();
    const criticalPct = Math.ceil(base) + 2;
    const emergencyPct = criticalPct + 1;
    expect(emergencyPct, 'the machine must have room for the test emergency').toBeLessThanOrEqual(99);
    const testConfig = JSON.stringify({ attentionPct: Math.max(50, criticalPct - 5), criticalPct, emergencyPct, preventiveBrake: false });
    const fake = await startFakePlayTree({ secret: 'SECRET-PHASE-4', workMb: 2048, growMbPerSec: 32, growMaxMb: 1024 });
    const app = await launchApp(undefined, { 'pressure.json': testConfig }, {
      AIOSON_OS_MONITOR_PLAY_ROOT_PID: String(fake.rootPid),
      AIOSON_OS_MONITOR_AGENT_HOME: agentHome,
    });
    try {
      const main = await app.page('/');
      const dialog = main.getByRole('dialog');
      // A janela de aviso existe desde o início, escondida (a emergência pede 10 s seguidos).
      expect(isAlertWindowVisible(app.proc.pid!)).toBe(false);

      // AC-PG-26: "Instalar…" abre o modal que nomeia o arquivo; o hook entra no settings.json do Claude Code.
      await openHealth(main);
      await main.locator('[data-aioson-id="link-pressure-settings"]').click();
      const claudeRow = main.locator('[data-aioson-id="session-notice-section"] [data-cli="claude"]');
      await expect(claudeRow).toContainText('não instalado', { timeout: 10_000 });
      await claudeRow.getByRole('button', { name: 'Instalar…' }).click();
      const settingsFile = join(agentHome, '.claude', 'settings.json');
      await expect(dialog).toContainText(settingsFile);
      await dialog.getByRole('button', { name: 'Instalar', exact: true }).click();
      await expect(claudeRow.locator('[data-aioson-id="hook-state-claude"]')).toHaveText('instalado');
      const installed = JSON.parse(readFileSync(settingsFile, 'utf8'));
      const command: string = installed.hooks.PostToolUseFailure.at(-1).hooks[0].command;
      expect(command).toContain('--session-notice --data-dir');

      // AC-PG-26: sem os dados do app, o exe com --session-notice sai 0, sem texto e em < 1 s, sem abrir janela.
      const started = Date.now();
      const bare = spawnSync(EXE, ['--session-notice', '--data-dir', join(agentHome, 'nada')], { input: '{}' });
      expect(Date.now() - started).toBeLessThan(1_000);
      expect(bare.status).toBe(0);
      expect(bare.stdout.length + bare.stderr.length).toBe(0);

      // AC-PG-21: com a emergência declarada, a janela por cima mostra a contagem do núcleo.
      await openHealth(main);
      const alert = await app.page('/alert');
      const countdown = alert.locator('[data-aioson-id="alert-countdown"]');
      await expect(countdown).toContainText('Encerrando cargo fake-build em fake-proj em', { timeout: 90_000 });
      await expect(countdown).toContainText('A sessão que o iniciou será avisada.');
      expect(isAlertWindowVisible(app.proc.pid!)).toBe(true);

      // AC-PG-22: "Cancelar" desarma; nada é encerrado e a escada diz quem cancelou.
      await alert.getByRole('button', { name: 'Cancelar' }).click();
      const step4 = main.locator('[data-aioson-id="degrau-4"]');
      await expect(step4).toContainText('cancelada por você às');
      await main.waitForTimeout(17_000);
      expect(isAlive(fake.workPid)).toBe(true);

      // AC-PG-22: com a emergência ainda lá, arma de novo em 2 min; sem resposta, encerra aos 15 s.
      await expect(alert.locator('[data-aioson-id="alert-seconds"]')).toBeVisible({ timeout: 150_000 });
      const shownAt = Date.now();
      await expect.poll(() => isAlive(fake.workPid), { timeout: 30_000, intervals: [250] }).toBe(false);
      const killedAfter = Date.now() - shownAt;
      expect(killedAfter).toBeGreaterThan(12_000);
      expect(killedAfter).toBeLessThan(20_000);

      // AC-PG-24 / AC-PG-28: "Pressão aliviada." com o aviso esperando a sessão.
      const relieved = main.locator('[data-aioson-id="pressure-relieved"]');
      await expect(relieved).toContainText('Pressão aliviada.', { timeout: 20_000 });
      await expect(relieved).toContainText(/A memória caiu de \d+% para \d+% depois da emergência\./);
      await expect(main.locator('[data-aioson-id="relieved-notice"]')).toHaveText(
        'Aviso para Claude Code: aguardando o próximo comando da sessão.',
      );
      await expect.poll(() => isAlertWindowVisible(app.proc.pid!), { timeout: 5_000 }).toBe(false);

      // AC-PG-27 / RULE-12: um processo fora da CLI de origem não recebe nada.
      const hookInput = JSON.stringify({ hook_event_name: 'PostToolUseFailure', session_id: 'fake', cwd: fake.project });
      const outsider = spawnSync(GIT_BASH, ['-c', command], { input: hookInput });
      expect(outsider.status).toBe(0);
      expect(outsider.stdout.toString()).toBe('');

      // O hook rodado pela CLI falsa (ancestral do build encerrado) recebe o aviso, uma vez.
      const delivered = await fake.runHookAsAgent(command, hookInput);
      expect(delivered.code).toBe(0);
      const output = JSON.parse(delivered.stdout);
      expect(output.hookSpecificOutput.hookEventName).toBe('PostToolUseFailure');
      const context: string = output.hookSpecificOutput.additionalContext;
      expect(context).toMatch(/^Aioson OS Monitor: encerrei `cargo fake-build` em fake-proj às \d\d:\d\d\. A memória da máquina ficou em \d+% por 10 s/);
      expect(context).toContain(`(emergência a partir de ${emergencyPct}%). Repita com -j 2.`);
      expect(context).not.toContain('SECRET-PHASE-4');
      const again = await fake.runHookAsAgent(command, hookInput);
      expect(again.code).toBe(0);
      expect(again.stdout).toBe('');
      await expect(main.locator('[data-aioson-id="relieved-notice"]')).toContainText('entregue a Claude Code às', { timeout: 10_000 });

      // RULE-08: cada passo da emergência foi para a auditoria com quem decidiu.
      await expect.poll(() => pressureAudits(app.dataDir).map((a) => `${a.action}:${a.decidedBy}`), { timeout: 10_000 }).toEqual(
        expect.arrayContaining(['emergencyCountdown:rule', 'emergencyCancel:owner', 'emergencyKill:rule']),
      );
    } finally {
      await stopApp(app);
      fake.stop();
      rmSync(agentHome, { recursive: true, force: true });
    }
    // Segurança: o Play real e os arquivos das CLIs reais do dono continuam iguais.
    expect(realPlayPriorities()).toBe(playBefore);
    expect(realHooks.map(fingerprint)).toEqual(realBefore);
  });
  test('phase 5 AC-PG-35 AC-PG-36 AC-PG-37 AC-PG-39 AC-PG-49 "Estou saindo…" turns away mode on for 2 h, step 2 pauses the newest heavy fake build without a modal, the mode survives killing the app with "Antes da última parada", the report lists the absence and "Desligar" ends it', async () => {
    test.setTimeout(300_000);
    const playBefore = realPlayPriorities();
    const fake = await startFakePlayTree({ secret: 'SECRET-PHASE-5', builds: 2, workMb: 1100 });
    const [older, newer] = fake.workPids;
    const memory = memoryPctFromPowerShell();
    expect(memory, 'the machine must be above the test critical threshold of 55%').toBeGreaterThan(57);
    // Limiares baixos (crítico 55), sem emergência; o início com o Windows desligado (BR-27).
    const testConfig = JSON.stringify({ attentionPct: 50, criticalPct: 55, emergencyPct: 99 });
    let app: RunningApp | null = await launchApp({ startWithWindows: false }, { 'pressure.json': testConfig }, { AIOSON_OS_MONITOR_PLAY_ROOT_PID: String(fake.rootPid) });
    const dataDir = app.dataDir;
    const awayFile = () => JSON.parse(readFileSync(join(dataDir, 'away.json'), 'utf8')).session;
    const awayAudits = () =>
      readFileSync(join(dataDir, 'audit.jsonl'), 'utf8')
        .split('\n')
        .filter((line) => line.includes('"away-mode"'))
        .map((line) => JSON.parse(line).event as string)
        // A volta real do dono (teclado ou mouse depois de 10 min) pode cair no meio do teste.
        .filter((event) => event !== 'returned');
    try {
      let main = await app.page('/');
      await openHealth(main);
      const step2 = main.locator('[data-aioson-id="degrau-2"]');
      // Com o dono presente, o degrau 2 só propõe (AC-PG-13).
      await expect(step2).toContainText('pede você', { timeout: 20_000 });
      expect(isSuspended(newer)).toBe(false);

      // AC-PG-35: "Estou saindo…" abre o modal com as durações, o que o app pode fazer e o aviso.
      await main.locator('[data-aioson-id="away-open"]').click();
      const dialog = main.getByRole('dialog', { name: 'Ligar o modo ausente' });
      await expect(dialog.getByRole('radio')).toHaveText(['2 h', '4 h', '8 h', 'até eu voltar']);
      await expect(dialog).toContainText('Encerrar órfãos, dev servers esquecidos e duplicados.');
      await expect(dialog.locator('[data-aioson-id="away-no-autostart"]')).toContainText('O início com o Windows está desligado');
      // "Cancelar" não liga nada.
      await dialog.getByRole('button', { name: 'Cancelar' }).click();
      await expect(dialog).toBeHidden();
      expect(existsSync(join(dataDir, 'away.json'))).toBe(false);
      await main.locator('[data-aioson-id="away-open"]').click();
      await dialog.getByRole('radio', { name: '2 h' }).click();
      await dialog.getByRole('button', { name: 'Ligar modo ausente' }).click();
      const banner = main.locator('[data-aioson-id="away-banner"]');
      await expect(banner).toContainText(/Modo ausente até \d{2}:\d{2}\./);
      const session = awayFile();
      expect(session.duration).toBe('hours2');
      expect(session.untilMs - session.startedAtMs).toBe(2 * 3_600_000);
      // A faixa aparece em todas as telas, "Saúde" fica "ausente" e a bandeja mostra até quando.
      await navLink(main, 'Histórico').click();
      await expect(banner).toBeVisible();
      await expect(main.locator('[data-aioson-id="nav-health-away"]')).toHaveText('ausente');
      const tray = await app.page('/tray');
      await expect(tray.locator('[data-aioson-id="tray-away"]')).toContainText(/ausente até \d{2}:\d{2}/);
      await expect(tray.getByRole('button', { name: 'Desligar modo ausente' })).toBeVisible();

      // AC-PG-36: no modo ausente, o degrau 2 pausa o build mais novo sozinho, sem modal; o mais antigo segue.
      await expect.poll(() => isSuspended(newer), { timeout: 20_000, intervals: [500] }).toBe(true);
      expect(isSuspended(older)).toBe(false);
      await expect(main.getByRole('dialog')).toHaveCount(0);
      await expect
        .poll(() => pressureAudits(dataDir).filter((a) => (a as unknown as { mode: string }).mode === 'away').map((a) => `${a.action}:${a.decidedBy}`), { timeout: 10_000 })
        .toEqual(expect.arrayContaining(['pause:rule']));

      // AC-PG-37 e AC-PG-49: o app morre à força com o modo ligado e volta ligado; a Saúde mostra
      // "Antes da última parada". Reaberto com limiares altos para não agir de novo.
      await killApp(app);
      app = null;
      writeFileSync(join(dataDir, 'pressure.json'), JSON.stringify({ attentionPct: 97, criticalPct: 98, emergencyPct: 99, preventiveBrake: false }));
      app = await launchApp(undefined, {}, { AIOSON_OS_MONITOR_PLAY_ROOT_PID: String(fake.rootPid) }, dataDir);
      main = await app.page('/');
      await expect(main.locator('[data-aioson-id="away-banner"]')).toContainText(/Modo ausente até \d{2}:\d{2}\./, { timeout: 15_000 });
      await expect.poll(() => isSuspended(newer), { timeout: 15_000, intervals: [500] }).toBe(false);
      expect(awayAudits()).toEqual(['on', 'resumed']);
      await openHealth(main);
      const lastStop = main.locator('[data-aioson-id="last-stop"]');
      await expect(lastStop.getByRole('heading', { name: 'Antes da última parada' })).toBeVisible();
      await expect(lastStop).toContainText('O Aioson OS Monitor parou às');
      await expect(lastStop).toContainText('sem fechar normalmente');
      await expect(lastStop.locator('[data-aioson-id="last-stop-peak"]')).toContainText('cargo fake-build · fake-proj');
      expect(existsSync(join(dataDir, 'pressure-last-stop.json'))).toBe(true);

      // AC-PG-39: o relatório lista a pausa do degrau 2 e a parada, com o gravador antes dela.
      await main.locator('[data-aioson-id="link-away-report"]').click();
      await expect(main.getByRole('heading', { name: 'Relatório da ausência' })).toBeVisible();
      const timeline = main.locator('[data-aioson-id="report-timeline"]');
      await expect(timeline.locator('tr', { hasText: 'Pausa' })).toContainText('cargo fake-build · fake-proj');
      await expect(timeline.locator('tr', { hasText: 'Pausa' })).toContainText('degrau 2');
      await expect(timeline.locator('tr', { hasText: 'O Aioson OS Monitor parou' })).toContainText('o modo ausente voltou ligado às');
      await expect(main.locator('[data-aioson-id="report-period"]')).toContainText('ainda ligado');
      await expect(main.locator('[data-aioson-id="last-stop"]')).toBeVisible();

      // AC-PG-37: "Desligar" na faixa termina o modo, no disco e na tela.
      await main.locator('[data-aioson-id="away-banner-off"]').click();
      await expect(main.locator('[data-aioson-id="away-banner"]')).toBeHidden();
      await expect(main.locator('[data-aioson-id="toast-action"]', { hasText: 'Modo ausente desligado.' })).toBeVisible();
      expect(awayFile().endedBy).toBe('owner');
      expect(awayAudits()).toEqual(['on', 'resumed', 'off']);
    } finally {
      if (app) await stopApp(app);
      else rmSync(dataDir, { recursive: true, force: true });
      fake.stop();
    }
    // Segurança: o Play real do dono continua com a mesma prioridade.
    expect(realPlayPriorities()).toBe(playBefore);
  });

  // Fase 6: smoke com as CLIs reais do dono (uma chamada de cada). As duas árvores falsas pesadas
  // sob a raiz falsa do Play deixam a pressão crítica nos limiares de teste; a IA só vê o retrato.
  for (const provider of ['claude', 'codex'] as const) {
    const name = provider === 'claude' ? 'Claude Code' : 'Codex';
    test(`phase 6 AC-PG-40 AC-PG-41 with the real ${provider} CLI the advisor is called 30 s after the brake and its answer shows validated in the ladder`, async () => {
      test.setTimeout(420_000);
      const playBefore = realPlayPriorities();
      const memory = memoryPctFromPowerShell();
      expect(memory, 'the machine must be above the test critical threshold of 55%').toBeGreaterThan(57);
      const fake = await startFakePlayTree({ secret: `SECRET-PHASE-6-${provider}`, workMb: 1100, builds: 2 });
      const testConfig = JSON.stringify({ attentionPct: 50, criticalPct: 55, emergencyPct: 99, preventiveBrake: false });
      const app = await launchApp({ aiProvider: provider, aiFallback: false, aiTimeoutSecs: 300 }, { 'pressure.json': testConfig }, {
        AIOSON_OS_MONITOR_PLAY_ROOT_PID: String(fake.rootPid),
      });
      try {
        const main = await app.page('/');
        await openHealth(main);
        await expect(main.locator('[data-aioson-id="degrau-1"]')).toContainText('aplicado', { timeout: 15_000 });
        const braked = Date.now();
        const label = main.locator('[data-aioson-id="advisor-label"]');
        await expect(label).toHaveText('IA conselheira');

        // AC-PG-40: a chamada sai 30 s depois do freio, uma por episódio.
        await expect(label).toContainText('IA analisando', { timeout: 45_000 });
        expect(Date.now() - braked).toBeGreaterThanOrEqual(26_000);
        // Com "só regras", o motivo dado pela CLI real e a auditoria da chamada saem no log da falha.
        try {
          await expect(label).toContainText(`IA conselheira · ${name}`, { timeout: 320_000 });
        } catch (err) {
          const why = await main.locator('[data-aioson-id="advisor-text"]').textContent().catch(() => null);
          const calls = existsSync(join(app.dataDir, 'audit.jsonl'))
            ? readFileSync(join(app.dataDir, 'audit.jsonl'), 'utf8').split('\n').filter((line) => line.includes('aiCall') || line.includes('aiCancelled')).join('\n')
            : '';
          console.log(`[phase 6 ${provider}] rules only: ${why}\n${calls}`);
          throw err;
        }

        // AC-PG-41: cada ação aparece validada: sugerida pela IA, proposta com botão ou descartada com o motivo.
        const advisor = main.locator('[data-aioson-id="advisor"]');
        console.log(`[phase 6 ${provider}] ${(await advisor.innerText()).replace(/\s+/g, ' ')}`);
        await expect(advisor.locator('.advice').first()).toBeVisible();
        // A linha de auditoria é gravada na leitura seguinte, com a memória e a CPU "depois".
        const read = () => pressureAudits(app.dataDir) as Array<{ action: string; decidedBy: string; reason?: string }>;
        await expect.poll(() => read().find((a) => a.action === 'aiCall')?.reason ?? '', { timeout: 10_000 }).toMatch(
          new RegExp(`^${name} respondeu em \\d+ s`),
        );
        const audits = read();
        expect(audits.filter((a) => a.action === 'aiCall')).toHaveLength(1);
        console.log(`[phase 6 ${provider}] audit: ${audits.filter((a) => a.decidedBy === 'ai').map((a) => `${a.action}:${a.reason ?? ''}`).join(' | ')}`);
      } finally {
        await stopApp(app);
        fake.stop();
      }
      expect(realPlayPriorities()).toBe(playBefore);
    });
  }

  test('phase 7 AC-PG-44 AC-PG-45 AC-PG-47 AC-PG-54 AC-PG-55 below the test disk warning the idle node_modules leaves alone as an "automático" batch, the target of the project with a fake Play process stays, and with the option off nothing leaves', async () => {
    test.setTimeout(240_000);
    const playBefore = realPlayPriorities();
    // Aviso de disco de teste acima do espaço livre real: abrir o app já conta como cruzamento.
    const warningGb = Math.min(200, Math.ceil(freeGbFromPowerShell()) + 20);
    // Limiares de memória acima desta máquina: a pressão fica normal e não segura a limpeza.
    const calm = { attentionPct: 97, criticalPct: 98, emergencyPct: 99, preventiveBrake: false };
    const on = autoCleanSandbox('autoclean-on');
    const fake = await startFakePlayTree({ secret: 'SECRET-PHASE-7', workMb: 64, projectDir: on.played });
    const startedAt = Date.now();
    let app: RunningApp | null = await launchApp(
      { scanRoots: [on.root], warningGb },
      { 'pressure.json': JSON.stringify({ ...calm, autoClean: true }) },
      { ...on.env, AIOSON_OS_MONITOR_PLAY_ROOT_PID: String(fake.rootPid) },
    );
    try {
      const main = await app.page('/');
      // AC-PG-44 / AC-PG-45: depois da análise do cruzamento, o lote automático sai sozinho.
      let auto: HistoryBatch | undefined;
      await expect
        .poll(
          async () => {
            const batches = await invokeIn<HistoryBatch[]>(main, 'get_history');
            auto = batches.find((batch) => batch.origin === 'automatic');
            return auto?.status ?? 'none';
          },
          { timeout: 120_000, intervals: [1_000] },
        )
        .toBe('done');
      expect(auto!.items.map((item) => [item.path, item.status])).toEqual([[on.idleModules, 'done']]);
      expect(existsSync(on.idleModules), 'the idle node_modules left').toBe(false);
      expect(existsSync(join(on.playedTarget, 'debug', 'app.exe')), 'the target of the project with a Play process stays').toBe(true);
      // O target continua na Revisão, esperando o dono.
      const snapshot = await invokeIn<{ report: { candidates: Array<{ path: string }> } }>(main, 'get_scan_snapshot');
      expect(snapshot.report.candidates.map((c) => c.path)).toContain(on.playedTarget);
      // A auditoria registra o lote com a origem.
      const audit = readFileSync(join(app.dataDir, 'audit.jsonl'), 'utf8');
      expect(audit).toMatch(/"kind":"batch-confirmed"[^\n]*"origin":"automatic"/);

      // AC-PG-45: a notificação diz o espaço liberado, com "Ver no Histórico".
      await expect
        .poll(() => toastsSince(startedAt).find((payload) => payload.includes('Limpeza automática:')) ?? '', { timeout: 15_000 })
        .toMatch(/Limpeza automática: [\d,]+ GB liberados[\s\S]*1 item regenerável saiu do C: sem confirmação[\s\S]*Ver no Histórico/);

      // AC-PG-55: o widget do Painel mostra a última limpeza automática e leva ao Histórico filtrado nela.
      await navLink(main, 'Painel').click();
      const widget = main.locator('[data-aioson-id="widget-autoclean"]');
      await expect(widget).toHaveAttribute('data-state', 'ready', { timeout: 10_000 });
      await expect(widget).toContainText(/hoje \d{2}:\d{2} · 1 item/);
      await expect(main.locator('[data-aioson-id="attention-uncertain"]')).toContainText('incertos esperando revisão');
      await widget.locator('[data-aioson-id="autoclean-last"]').click();
      await expect(main.getByRole('heading', { name: 'Limpezas anteriores' })).toBeVisible();
      await expect(main.locator('[data-aioson-id="history-filter"]')).toBeVisible();
      await expect(main.locator(`[data-aioson-id="hist-trigger-${auto!.id}"]`)).toContainText('automático');
      await expect(main.locator(`[data-aioson-id="hist-items-${auto!.id}"]`)).toContainText('apagado');

      // AC-PG-54: ligada, a Revisão e as Configurações nomeiam a exceção.
      await navLink(main, 'Revisão').click();
      await expect(main.locator('[data-aioson-id="review-context"]')).toHaveText('revisão · só o regenerável livre sai sozinho');
      await navLink(main, 'Configurações').click();
      await expect(main.locator('[data-aioson-id="settings-safety"]')).toContainText('exceto o regenerável livre na limpeza automática');
      // AC-PG-47 / AC-PG-51: o interruptor desliga na hora; os textos voltam e o estado fica no arquivo.
      await main.locator('[data-aioson-id="link-pressure-settings"]').click();
      const toggle = main.getByRole('switch', { name: 'Limpeza automática do regenerável' });
      await expect(toggle).toHaveAttribute('aria-checked', 'true');
      await toggle.click();
      await expect(toggle).toHaveAttribute('aria-checked', 'false');
      expect(JSON.parse(readFileSync(join(app.dataDir, 'pressure.json'), 'utf8')).autoClean).toBe(false);
      await navLink(main, 'Configurações').click();
      await expect(main.locator('[data-aioson-id="settings-safety"]')).toHaveText(
        'Tudo aqui é seu. As regras de segurança (nada sai sem confirmação, a IA nunca apaga) não têm chave para desligar.',
        { timeout: 5_000 },
      );
    } finally {
      await stopApp(app);
      app = null;
      fake.stop();
    }

    // AC-PG-47: com a opção desligada, o mesmo cruzamento analisa e nada sai sem confirmação.
    const off = autoCleanSandbox('autoclean-off');
    app = await launchApp(
      { scanRoots: [off.root], warningGb },
      { 'pressure.json': JSON.stringify({ ...calm, autoClean: false }) },
      off.env,
    );
    try {
      const main = await app.page('/');
      await expect
        .poll(async () => (await invokeIn<{ report: { candidates: Array<{ path: string }> } | null }>(main, 'get_scan_snapshot')).report?.candidates.length ?? 0, {
          timeout: 60_000,
          intervals: [1_000],
        })
        .toBeGreaterThan(0);
      await main.waitForTimeout(8_000);
      expect(existsSync(join(off.idleModules, 'a', 'index.js')), 'nothing leaves with the option off').toBe(true);
      expect(await invokeIn<HistoryBatch[]>(main, 'get_history')).toEqual([]);
      await navLink(main, 'Revisão').click();
      await expect(main.locator('[data-aioson-id="review-context"]')).toHaveText('revisão · nada sai sem você');
    } finally {
      await stopApp(app);
      rmSync(on.base, { recursive: true, force: true });
      rmSync(off.base, { recursive: true, force: true });
    }
    // Segurança: o Play real do dono continua com a mesma prioridade.
    expect(realPlayPriorities()).toBe(playBefore);
  });
});
