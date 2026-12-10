// Leituras de pressão de exemplo para os testes de tela (não entra no app).
import type { EmergencyView, LadderView, NoticeView, PressureView, WorkTree } from './pressure';

const GB = 1024 ** 3;

export function tree(overrides: Partial<WorkTree> = {}): WorkTree {
  return {
    id: '113-1700000130',
    rootPid: 113,
    rootStartedAtS: 1_700_000_130,
    kind: 'work',
    label: 'cargo build',
    project: 'aioson-play',
    command: 'cargo build --release',
    cwd: 'C:\\dev\\aioson-play',
    processes: ['rustc.exe ×12', 'cargo.exe'],
    processCount: 13,
    memoryBytes: 6.8 * GB,
    cpuPct: 58,
    ageSecs: 660,
    growthMbPerMin: 210,
    ports: [],
    origin: 'claude · sessão do aioson-play',
    originKind: 'agent',
    guard: null,
    stale: null,
    isBuildOrTest: true,
    isHeavy: true,
    brake: null,
    neverTouch: null,
    pausedUntilMs: null,
    ...overrides,
  };
}

/** A escada em repouso, com o freio preventivo ligado; `rest` troca os degraus 2 e 3. */
export function ladder(
  overrides: Partial<LadderView['brake']> = {},
  preventiveOn = true,
  rest: { pause?: Partial<LadderView['pause']>; stale?: Partial<LadderView['stale']> } = {},
): LadderView {
  return {
    brake: { status: 'idle', tree: null, atMs: null, decidedBy: null, reason: null, ...overrides },
    preventiveOn,
    pause: { paused: null, proposal: null, resumed: null, maxMins: 5, ...rest.pause },
    stale: { candidates: [], done: null, ...rest.stale },
  };
}

/** O degrau 4 desarmado; `overrides` liga a contagem, o encerramento, o teto… */
export function emergency(overrides: Partial<EmergencyView> = {}): EmergencyView {
  return {
    kind: null,
    countdown: null,
    culprit: null,
    nothingToKill: false,
    outsideTop: null,
    cancelled: null,
    lastKill: null,
    skipped: null,
    refused: null,
    killsInEpisode: 0,
    limitReached: false,
    cooldownUntilMs: null,
    cap: null,
    ...overrides,
  };
}

export function notice(overrides: Partial<NoticeView> = {}): NoticeView {
  return {
    id: 'n-1',
    createdAtMs: 1_000_000,
    cli: 'claude',
    treeId: '113-1700000130',
    tree: 'playwright test',
    project: 'aioson-os-monitor',
    action: 'killed',
    text: 'Aioson OS Monitor: encerrei `playwright test` em aioson-os-monitor às 14:32. A memória da máquina ficou em 96% por 10 s (emergência a partir de 95%). Repita com --workers=2.',
    state: 'waiting',
    deliveredAtMs: null,
    reason: null,
    ...overrides,
  };
}

export function view(overrides: Partial<PressureView> = {}): PressureView {
  return {
    readAtMs: 1_000_000,
    sample: {
      memoryPct: 62,
      physicalPct: 62,
      commitPct: 40,
      usedPhysBytes: 19.8 * GB,
      totalPhysBytes: 31.9 * GB,
      commitUsedBytes: 20 * GB,
      commitLimitBytes: 50.9 * GB,
      cpuPct: 34,
    },
    sampleError: null,
    memoryState: 'normal',
    cpuState: 'normal',
    cpuHighSinceMs: null,
    episodeStartedAtMs: null,
    playOpen: true,
    trees: [tree()],
    outside: [{ name: 'vmmemwsl', memoryBytes: 6.1 * GB, count: 1 }],
    processesError: null,
    thresholds: { attentionPct: 80, criticalPct: 90, emergencyPct: 95, cpuSaturatedPct: 90, cpuWindowSecs: 60 },
    brakedCount: 0,
    awayMode: false,
    away: null,
    ladder: ladder(),
    emergency: emergency(),
    notices: [],
    advisor: { status: 'idle', provider: null, reason: null, atMs: null, summary: null, items: [], guides: [] },
    autoClean: { enabled: true, waiting: null },
    ...overrides,
  };
}
