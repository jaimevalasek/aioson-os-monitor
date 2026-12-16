// The fixture lives outside the real Play process tree. The monitor under test selects it by PID.
//
//   monitor-e2e-play.exe → claude.exe → cmd.exe → cargo.exe fake-build
//                        → launcher.exe → vite.exe (with `lost: true`)
//
// O `cargo.exe fake-build --token=<segredo>` segura `workMb` de memória e fica vivo até o fim; com
// `growMbPerSec`, cresce a cada segundo até `growMaxMb` a mais. Com `builds: 2`, o agente sobe um
// segundo build 1,5 s depois (o mais novo). Com `lost: true`, o `launcher.exe` sobe um `vite.exe`
// solto e sai quando o teste chama `releaseLauncher()`: o vite fica com o pai morto, depois de o app
// tê-lo visto dentro do Play. `runHookAsAgent()` faz o `claude.exe` falso rodar um comando de hook no
// Git Bash, como o Claude Code: o hook fica com a CLI falsa como ancestral.
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const START_ROOT = `
const { spawn } = require('node:child_process');
const [executable, ...args] = process.argv.slice(1);
const root = spawn(executable, args, { detached: true, stdio: 'ignore', windowsHide: true });
root.once('spawn', () => {
  process.stdout.write(String(root.pid));
  root.unref();
});
`;

const STOP_WITH_TEST = `
const ownerPid = Number(process.env.FAKE_PLAY_OWNER_PID);
setInterval(() => {
  try {
    process.kill(ownerPid, 0);
  } catch (error) {
    if (error.code === 'ESRCH') process.exit(0);
  }
}, 1000).unref();
`;

const PLAY_SCRIPT = `
${STOP_WITH_TEST}
const { spawn } = require('node:child_process');
const { existsSync } = require('node:fs');
const { join } = require('node:path');
const [claude, agentScript, project] = process.argv.slice(2);
const start = join(process.env.FAKE_PLAY_PIDS, 'start');
const deadline = Date.now() + 20_000;
const gate = setInterval(() => {
  if (!existsSync(start)) {
    if (Date.now() >= deadline) process.exit(1);
    return;
  }
  clearInterval(gate);
  spawn(claude, [agentScript], { cwd: project, stdio: 'ignore', windowsHide: true });
  const lost = process.env.FAKE_PLAY_LOST && JSON.parse(process.env.FAKE_PLAY_LOST);
  if (lost) spawn(lost.launcher, [lost.launcherScript], { cwd: project, stdio: 'ignore', windowsHide: true });
  setInterval(() => {}, 60_000);
}, 50);
`;

const AGENT_SCRIPT = `
${STOP_WITH_TEST}
const { spawn } = require('node:child_process');
const { existsSync, readdirSync, readFileSync, writeFileSync } = require('node:fs');
const { join } = require('node:path');
const { cargo, secret, builds, bash } = JSON.parse(process.env.FAKE_PLAY_AGENT);
// Pedidos do teste para rodar um hook como esta CLI: run-hook-<n>.json → hook-out-<n>.json.
const handled = new Set();
setInterval(() => {
  for (const name of readdirSync(process.env.FAKE_PLAY_PIDS)) {
    const match = /^run-hook-([0-9]+)[.]json$/.exec(name);
    if (!match || handled.has(name)) continue;
    handled.add(name);
    const request = JSON.parse(readFileSync(join(process.env.FAKE_PLAY_PIDS, name), 'utf8'));
    const child = spawn(bash, ['-c', request.command], { stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true });
    let stdout = '';
    let stderr = '';
    child.stdout.on('data', (d) => (stdout += d));
    child.stderr.on('data', (d) => (stderr += d));
    child.on('close', (code) => {
      writeFileSync(join(process.env.FAKE_PLAY_PIDS, 'hook-out-' + match[1] + '.json'), JSON.stringify({ code, stdout, stderr }));
    });
    child.stdin.end(request.input);
  }
}, 200);
for (let index = 0; index < builds; index++) {
  setTimeout(() => {
    spawn('cmd.exe', ['/d', '/c', cargo, 'fake-build', '--token=' + secret], {
      cwd: process.cwd(), stdio: 'ignore', windowsHide: true,
      env: { ...process.env, FAKE_PLAY_BUILD_INDEX: String(index) },
    });
  }, index * 1_500);
}
setInterval(() => {}, 60_000);
`;

// Sobe o vite solto (o libuv só solta o filho do job do pai com detached) e sai quando o teste pede.
const LAUNCHER_SCRIPT = `
${STOP_WITH_TEST}
const { spawn } = require('node:child_process');
const { existsSync } = require('node:fs');
const { join } = require('node:path');
const lost = JSON.parse(process.env.FAKE_PLAY_LOST);
spawn(lost.vite, [lost.viteScript], { cwd: process.cwd(), stdio: 'ignore', windowsHide: true, detached: true }).unref();
setInterval(() => { if (existsSync(join(process.env.FAKE_PLAY_PIDS, 'release-launcher'))) process.exit(0); }, 300);
`;

const VITE_SCRIPT = `
${STOP_WITH_TEST}
const { writeFileSync } = require('node:fs');
const { join } = require('node:path');
writeFileSync(join(process.env.FAKE_PLAY_PIDS, 'lost.pid'), String(process.pid));
setInterval(() => {}, 60_000);
`;

// O "build": segura memória de verdade (páginas tocadas) e grava o próprio PID.
const BUILD_SCRIPT = `
${STOP_WITH_TEST}
const { writeFileSync } = require('node:fs');
const { join } = require('node:path');
const held = Buffer.alloc(Number(process.env.FAKE_PLAY_WORK_MB) * 1024 * 1024, 1);
const index = Number(process.env.FAKE_PLAY_BUILD_INDEX || 0);
writeFileSync(join(process.env.FAKE_PLAY_PIDS, index === 0 ? 'work.pid' : 'work-' + index + '.pid'), String(process.pid));
const grow = Number(process.env.FAKE_PLAY_GROW_MB || 0);
const growMax = Number(process.env.FAKE_PLAY_GROW_MAX_MB || 0);
const extra = [];
setInterval(() => {
  held[0] = (held[0] + 1) % 255;
  if (grow > 0 && extra.length * grow < growMax) extra.push(Buffer.alloc(grow * 1024 * 1024, 1));
}, 1_000);
`;

/**
 * @param {string} file
 * @param {string} what
 * @returns {Promise<number>}
 */
async function waitForPid(file, what) {
  const deadline = Date.now() + 20_000;
  while (!existsSync(file)) {
    if (Date.now() > deadline) throw new Error(`a árvore falsa do Play não subiu ${what}`);
    await new Promise((r) => setTimeout(r, 200));
  }
  return Number(readFileSync(file, 'utf8'));
}

/** O Git Bash, que o Claude Code usa para os hooks no Windows. */
export const GIT_BASH = String.raw`C:\Program Files\Git\bin\bash.exe`;

/**
 * Sobe a árvore e espera os `cargo.exe` (e o `vite.exe`) estarem vivos. Com `projectDir`, a sessão
 * e o build trabalham nessa pasta (um projeto de uma raiz de varredura de teste); o `fake-build`
 * gravado nela fica com 40 dias, para o projeto continuar inativo.
 * @param {{ secret: string, workMb?: number, builds?: number, lost?: boolean, growMbPerSec?: number, growMaxMb?: number, projectDir?: string }} options
 */
export async function startFakePlayTree({ secret, workMb = 256, builds = 1, lost = false, growMbPerSec = 0, growMaxMb = 0, projectDir }) {
  const base = mkdtempSync(join(tmpdir(), 'aioson-os-monitor-fake-play-'));
  const dirs = { play: join(base, 'play'), bin: join(base, 'bin'), scripts: join(base, 'scripts'), pids: join(base, 'pids') };
  for (const dir of Object.values(dirs)) mkdirSync(dir, { recursive: true });
  const project = projectDir ?? join(base, 'projects', 'fake-proj');
  if (!projectDir) mkdirSync(join(project, '.git'), { recursive: true });

  const exe = {
    play: join(dirs.play, 'monitor-e2e-play.exe'),
    claude: join(dirs.bin, 'claude.exe'),
    cargo: join(dirs.bin, 'cargo.exe'),
    ...(lost ? { launcher: join(dirs.bin, 'launcher.exe'), vite: join(dirs.bin, 'vite.exe') } : {}),
  };
  for (const path of Object.values(exe)) copyFileSync(process.execPath, path);
  writeFileSync(join(dirs.scripts, 'play.cjs'), PLAY_SCRIPT);
  writeFileSync(join(dirs.scripts, 'agent.cjs'), AGENT_SCRIPT);
  // `cargo.exe fake-build` roda o arquivo `fake-build` da pasta do projeto.
  writeFileSync(join(project, 'fake-build'), BUILD_SCRIPT);
  if (projectDir) {
    const old = new Date(Date.now() - 40 * 24 * 60 * 60 * 1000);
    utimesSync(join(project, 'fake-build'), old, old);
  }
  writeFileSync(join(dirs.scripts, 'launcher.cjs'), LAUNCHER_SCRIPT);
  writeFileSync(join(dirs.scripts, 'vite.cjs'), VITE_SCRIPT);
  const lostEnv = lost
    ? { FAKE_PLAY_LOST: JSON.stringify({ launcher: exe.launcher, launcherScript: join(dirs.scripts, 'launcher.cjs'), vite: exe.vite, viteScript: join(dirs.scripts, 'vite.cjs') }) }
    : {};

  /** @type {number[]} */
  const workPids = [];
  /** @type {number | null} */
  let lostPid = null;
  /** @type {number | undefined} */
  let rootPid;
  try {
    // Wait for the intermediary to exit before creating work. A live Play then has no
    // parent chain to the fixture and cannot apply its own brake to the same process.
    rootPid = Number(execFileSync(process.execPath, [
      '--input-type=commonjs', '-e', START_ROOT,
      exe.play, join(dirs.scripts, 'play.cjs'), exe.claude, join(dirs.scripts, 'agent.cjs'), project,
    ], {
      encoding: 'utf8',
      windowsHide: true,
      timeout: 10_000,
      env: {
        ...process.env,
        FAKE_PLAY_AGENT: JSON.stringify({ cargo: exe.cargo, secret, builds, bash: GIT_BASH }),
        FAKE_PLAY_GROW_MB: String(growMbPerSec),
        FAKE_PLAY_GROW_MAX_MB: String(growMaxMb),
        ...lostEnv,
        FAKE_PLAY_WORK_MB: String(workMb),
        FAKE_PLAY_PIDS: dirs.pids,
        FAKE_PLAY_OWNER_PID: String(process.pid),
      },
    }));
    if (!Number.isSafeInteger(rootPid) || rootPid <= 0) throw new Error('Invalid test root PID');
    writeFileSync(join(dirs.pids, 'start'), '');
    for (let index = 0; index < builds; index++) {
      workPids.push(await waitForPid(join(dirs.pids, index === 0 ? 'work.pid' : `work-${index}.pid`), `o cargo.exe ${index + 1}`));
    }
    lostPid = lost ? await waitForPid(join(dirs.pids, 'lost.pid'), 'o vite.exe') : null;
  } catch (err) {
    if (rootPid && Number.isSafeInteger(rootPid) && rootPid > 0) stopTree(rootPid);
    throw err;
  }
  let hookRuns = 0;

  return {
    rootPid,
    workPid: workPids[0],
    /** Do mais antigo ao mais novo. */
    workPids,
    lostPid,
    project,
    /** O `launcher.exe` sai: o `vite.exe` fica com o pai morto. */
    releaseLauncher() {
      writeFileSync(join(dirs.pids, 'release-launcher'), '');
    },
    /**
     * O `claude.exe` falso roda `command` no Git Bash com `input` na entrada, como um hook.
     * @param {string} command
     * @param {string} input
     * @returns {Promise<{ code: number, stdout: string, stderr: string, ms: number }>}
     */
    async runHookAsAgent(command, input) {
      hookRuns += 1;
      const out = join(dirs.pids, `hook-out-${hookRuns}.json`);
      const started = Date.now();
      writeFileSync(join(dirs.pids, `run-hook-${hookRuns}.json`), JSON.stringify({ command, input }));
      const deadline = Date.now() + 20_000;
      while (!existsSync(out)) {
        if (Date.now() > deadline) throw new Error('a CLI falsa não rodou o hook');
        await new Promise((r) => setTimeout(r, 100));
      }
      await new Promise((r) => setTimeout(r, 50));
      return { ...JSON.parse(readFileSync(out, 'utf8')), ms: Date.now() - started };
    },
    stop() {
      stopTree(rootPid);
      for (const pid of [...workPids, ...(lostPid ? [lostPid] : [])]) stopTree(pid);
      rmSync(base, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
    },
  };
}

/** @param {number} pid */
function stopTree(pid) {
  try {
    execFileSync('taskkill', ['/PID', String(pid), '/T', '/F'], { stdio: 'ignore' });
  } catch {
    // The process may have already exited.
  }
}
