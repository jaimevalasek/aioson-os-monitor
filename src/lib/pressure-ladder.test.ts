// AC-PG-13, AC-PG-14, AC-PG-16, AC-PG-20 a AC-PG-25, AC-PG-28, AC-PG-33: textos dos degraus 2 a 4,
// do aviso à sessão e dos modais de pausar e encerrar.
import { describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { formatClock } from './format';
import { noticeStateText, type EmergencyTarget } from './pressure';
import { emergency, ladder, notice, tree, view } from './pressure.fixtures';
import { formatCountdown, killStaleModalText, killTreeModalText, ladderSteps, pauseModalText } from './pressure-ladder';

const GB = 1024 ** 3;
const playwright = { id: 'p-1', label: 'playwright test', project: 'aioson-os-monitor' };
const at = 1_700_000_000_000;

describe('AC-PG-13 pause step', () => {
  it('after a resume says why and that the tree is not paused again in the episode', () => {
    const resumed = { tree: playwright, atMs: at, cause: 'memoryCalm' as const };
    const step = ladderSteps(view({ memoryState: 'critical', ladder: ladder({}, true, { pause: { resumed } }) }))[1];
    expect(step.state).toBe(
      `playwright test · aioson-os-monitor retomado às ${formatClock(at)}: a memória caiu abaixo de 80%. Não volta a ser pausado neste episódio.`,
    );
    expect(step.action).toBeNull();
  });

  it('shows the ceiling from the settings and counts down to it', () => {
    const paused = { tree: playwright, other: null, atMs: at, untilMs: at + 120_000, decidedBy: 'owner' as const, resumeOnMemory: false };
    const steps = ladderSteps(view({ ladder: ladder({}, true, { pause: { paused, maxMins: 2 } }) }), at + 30_500);
    expect(steps[1].what).toBe('Com dois trabalhos pesados ao mesmo tempo, congela o mais novo até o outro terminar. No máximo 2 min.');
    expect(steps[1].state).toBe(`playwright test · aioson-os-monitor pausado às ${formatClock(at)}. Retoma em 1:30.`);
    expect(formatCountdown(-5)).toBe('0:00');
  });

  it('AC-PG-33 a failed process reading stops the ladder but keeps "Retomar agora" for a paused tree', () => {
    const paused = { tree: playwright, other: null, atMs: at, untilMs: at + 60_000, decidedBy: 'owner' as const, resumeOnMemory: false };
    const steps = ladderSteps(view({ processesError: 'negado', trees: [], ladder: ladder({}, true, { pause: { paused } }) }), at);
    expect(steps[1].action).toMatchObject({ kind: 'resume', label: 'Retomar agora', treeId: 'p-1' });
    expect(steps[2].state).toBe('Parada até a próxima leitura boa dos processos.');
  });

  it('the modal without another heavy job or memory pressure waits for the owner', () => {
    const text = pauseModalText({ tree: playwright, other: null, growthMbPerMin: 0, resumeOnMemory: false }, view());
    expect(text.consequence).toBe('Fica congelado até você retomar, por no máximo 5 min. Nesse tempo, o agente que rodou o comando vê o comando parado.');
    expect(text.rows[1].value).toBe('0 GB: só para a CPU e o crescimento');
  });
});

describe('AC-PG-14 stale step', () => {
  it('once done in the episode shows what was killed and the memory returned', () => {
    const done = { atMs: at, trees: [{ id: 'v', label: 'vite', project: 'site' }], freedBytes: 0.9 * GB };
    const step = ladderSteps(view({ memoryState: 'critical', ladder: ladder({}, true, { stale: { done } }) }))[2];
    expect(step.chip).toEqual({ text: 'feito', tone: 'ok' });
    expect(step.state).toBe(`1 encerrado às ${formatClock(at)}: vite · site. 0,9 GB devolvidos.`);
  });

  it('a single candidate is named in the button and the modal is singular', () => {
    const candidate = { tree: { id: 'v', label: 'vite', project: 'site' }, mark: { kind: 'duplicate' as const, reason: 'duplicado: o mesmo comando roda 2 vezes nesta pasta' }, memoryBytes: GB, processCount: 1 };
    const step = ladderSteps(view({ cpuState: 'saturated', ladder: ladder({}, true, { stale: { candidates: [candidate] } }) }))[2];
    expect(step.action?.label).toBe('Encerrar vite…');
    const text = killStaleModalText([candidate]);
    expect(text.title).toBe('Encerrar 1 processo sem dono vivo?');
    expect(text.consequence).toBe('Não dá para desfazer. Ele não tem terminal vivo do Play. Devolve 1,0 GB.');
    expect(text.confirmLabel).toBe('Encerrar');
  });
});

describe('AC-PG-16 kill modal from the detail', () => {
  it('a stale tree states the reason; terminal work says the command stops midway', () => {
    const stale = tree({ stale: { kind: 'orphan', reason: 'órfão: o processo pai morreu há 2 h' }, origin: 'terminal do Play já fechado' });
    expect(killTreeModalText(stale).consequence).toBe('Não dá para desfazer. Órfão: o processo pai morreu há 2 h.');
    const terminal = tree({ origin: 'terminal do Play' });
    expect(killTreeModalText(terminal).consequence).toBe('Não dá para desfazer. É trabalho ativo: o comando para no meio.');
  });
});

// ---------- degrau 4 e aviso à sessão (AC-PG-20 a AC-PG-25, AC-PG-28) ----------

const target: EmergencyTarget = {
  tree: { id: 'p-1', label: 'playwright test', project: 'aioson-os-monitor' },
  process: null,
  memoryBytes: 3.1 * GB,
  growthMbPerMin: 210,
  origin: 'claude · sessão do aioson-os-monitor',
};

describe('AC-PG-21 emergency step while counting down', () => {
  it('shows the target, the seconds left and "Cancelar" with "Encerrar agora"', () => {
    const countdown = { kind: 'memory' as const, target, startedAtMs: at, deadlineMs: at + 15_000 };
    const step = ladderSteps(view({ memoryState: 'emergency', emergency: emergency({ kind: 'memory', countdown }) }), at + 3_200)[3];
    expect(step.status).toBe('firing');
    expect(step.chip).toEqual({ text: 'disparada', tone: 'crit' });
    expect(step.state).toBe('Encerrando playwright test · aioson-os-monitor em 12 s. É o que mais cresce: +210 MB/min.');
    expect(step.action).toEqual({ kind: 'cancel-emergency', label: 'Cancelar' });
    expect(step.secondary).toEqual({ kind: 'kill-now', label: 'Encerrar agora' });
  });
});

describe('AC-PG-22 cancelled emergency', () => {
  it('says "cancelada por você às HH:MM" and when it rearms', () => {
    const cancelled = { atMs: at, rearmAtMs: at + 120_000, target: target.tree };
    const step = ladderSteps(view({ memoryState: 'emergency', emergency: emergency({ kind: 'memory', cancelled }) }), at + 10_000)[3];
    expect(step.state).toBe(`Emergência cancelada por você às ${formatClock(at)}. Arma de novo às ${formatClock(at + 120_000)} se continuar.`);
    expect(step.action).toBeNull();
  });
});

describe('AC-PG-20 emergency without anything to kill', () => {
  it('says "nada que o app possa encerrar" with the biggest consumer outside the Play', () => {
    const e = emergency({ kind: 'memory', nothingToKill: true, outsideTop: { name: 'vmmemWSL.exe', memoryBytes: 8 * GB, count: 1 } });
    const step = ladderSteps(view({ memoryState: 'emergency', emergency: e }))[3];
    expect(step.state).toBe(
      'Emergência, mas nada que o app possa encerrar: nenhum trabalho pesado do Play fora do "nunca tocar". O que mais usa memória está fora do Play: vmmemWSL (8,0 GB).',
    );
  });

  it('armed under pressure names the current target', () => {
    const step = ladderSteps(view({ memoryState: 'critical', emergency: emergency({ culprit: target }) }))[3];
    expect(step.status).toBe('armed');
    expect(step.state).toBe('Dispara com 95% por 10 s, ou se a escada acabar e a memória continuar subindo. Alvo agora: playwright test · aioson-os-monitor.');
  });
});

describe('AC-PG-24 after the emergency kill', () => {
  it('shows memory before and after, the memory given back and the session notice state', () => {
    const lastKill = { kind: 'memory' as const, target, atMs: at, decidedBy: 'rule' as const, memoryBeforePct: 96, memoryAfterPct: 84, cpuBeforePct: 71 };
    const v = view({ memoryState: 'critical', emergency: emergency({ lastKill, killsInEpisode: 1 }), notices: [notice({ treeId: 'p-1' })] });
    const step = ladderSteps(v)[3];
    expect(step.status).toBe('done');
    expect(step.state).toBe(`playwright test · aioson-os-monitor encerrado às ${formatClock(at)}. 3,1 GB devolvidos. A memória foi de 96% para 84%.`);
    expect(step.note).toEqual({ meta: 'aviso para Claude Code · aguardando o próximo comando da sessão', text: notice().text });
  });

  it('after 3 kills says the app stopped killing in the episode', () => {
    const lastKill = { kind: 'memory' as const, target, atMs: at, decidedBy: 'rule' as const, memoryBeforePct: 97, memoryAfterPct: null, cpuBeforePct: null };
    const step = ladderSteps(view({ memoryState: 'emergency', emergency: emergency({ kind: 'memory', lastKill, killsInEpisode: 3, limitReached: true }) }))[3];
    expect(step.state).toContain('Foram 3 encerramentos neste episódio: o app parou de encerrar.');
  });

  it('a refused kill shows the reason and that the target does not change (RULE-14)', () => {
    const refused = { atMs: at, target: target.tree, reason: 'o Windows recusou encerrar o processo (acesso negado)' };
    const step = ladderSteps(view({ memoryState: 'emergency', emergency: emergency({ kind: 'memory', refused }) }))[3];
    expect(step.chip).toEqual({ text: 'recusado', tone: 'crit' });
    expect(step.state).toBe('Não deu para encerrar playwright test · aioson-os-monitor: o Windows recusou encerrar o processo (acesso negado). O app não troca de alvo.');
  });
});

describe('AC-PG-25 CPU cap', () => {
  it('shows the cap with "Desfazer"', () => {
    const cap = { tree: { id: 't-7', label: 'npm run dev', project: 'site' }, atMs: at };
    const step = ladderSteps(view({ cpuState: 'emergency', emergency: emergency({ kind: 'cpu', cap }) }))[3];
    expect(step.state).toBe(`npm run dev · site limitado a 50% da CPU desde ${formatClock(at)}. Sai quando a CPU ficar 60 s fora da saturação.`);
    expect(step.action).toEqual({ kind: 'uncap', label: 'Desfazer', treeId: 't-7' });
  });
});

describe('AC-PG-28 session notice states', () => {
  it('waiting, delivered to the CLI at HH:MM, and not delivered with why', () => {
    expect(noticeStateText(notice())).toBe('aguardando o próximo comando da sessão');
    expect(noticeStateText(notice({ state: 'delivered', deliveredAtMs: at, cli: 'codex' }))).toBe(`entregue a Codex às ${formatClock(at)}`);
    expect(noticeStateText(notice({ state: 'notDelivered', reason: 'noHook' }))).toBe('não entregue: o aviso não está instalado no Claude Code');
    expect(noticeStateText(notice({ state: 'notDelivered', reason: 'expired' }))).toBe('não entregue: a sessão não rodou nenhum comando em 30 min');
  });

  it('a paused tree shows its notice under step 2', () => {
    const paused = { tree: playwright, other: null, atMs: at, untilMs: at + 300_000, decidedBy: 'owner' as const, resumeOnMemory: false };
    const v = view({ ladder: ladder({}, true, { pause: { paused } }), notices: [notice({ treeId: 'p-1', action: 'paused', state: 'delivered', deliveredAtMs: at })] });
    expect(ladderSteps(v, at)[1].note?.meta).toBe(`aviso para Claude Code · entregue a Claude Code às ${formatClock(at)}`);
  });
});
