import { fireEvent, render, screen } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import RecoveryEpisode from '$lib/components/RecoveryEpisode.svelte';
import { recoveryResult, type RecoveryPoint, type RecoveryAttempt } from '$lib/pressure';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), isTauri: () => false }));

function point(atMs: number, used: number): RecoveryPoint {
  return {
    atMs, groups: null,
    sample: { memoryPct: 90, physicalPct: used, commitPct: 90, usedPhysBytes: used * 2 ** 30,
      totalPhysBytes: 100 * 2 ** 30, commitUsedBytes: 90 * 2 ** 30, commitLimitBytes: 100 * 2 ** 30, cpuPct: 20 },
  };
}

const attempt: RecoveryAttempt = { before: point(1000, 80), first: point(3000, 79), after: point(61000, 80),
  action: 'returned', target: '123-456', finished: true, changed: false };

it('AC-SR-06 uses the same physical baseline even under higher commit pressure', () => {
  expect(recoveryResult(attempt, true)).toBe('transient');
  expect(recoveryResult({ ...attempt, after: point(61000, 78) }, false)).toBe('sustained');
  expect(recoveryResult({ ...attempt, first: point(3000, 80) }, true)).toBe('contained');
  expect(recoveryResult({ ...attempt, first: point(3000, 80) }, false)).toBe('unchanged');
});

it('AC-SR-07 keeps gaps distinct from pending and shows the last episode', () => {
  expect(recoveryResult({ ...attempt, finished: false, after: null }, true)).toBe('watching');
  expect(recoveryResult({ ...attempt, after: null }, true)).toBe('missing');
  render(RecoveryEpisode, { recovery: { enabled: true, episode: { trigger: attempt.before, earlyTarget: null,
    status: 'normal', attempts: [attempt], concurrent: true, incomplete: false, endedAtMs: 62000 } } });
  expect(screen.getByText(/Queda transitória/)).toBeTruthy();
  expect(screen.getByText(/Outro trabalho terminou/)).toBeTruthy();
  expect(screen.getAllByText(/Grupos não medidos/).length).toBeGreaterThan(0);
});

it('AC-SR-04 cancels before IPC and preserves the setting on a save error', async () => {
  render(RecoveryEpisode, { recovery: { enabled: false, episode: null } });
  const start = screen.getByRole('button', { name: 'Retomar alívio preventivo' });
  await fireEvent.click(start);
  await fireEvent.click(screen.getByRole('button', { name: 'Cancelar' }));
  expect(invoke).not.toHaveBeenCalled();
  vi.mocked(invoke).mockRejectedValueOnce('falha de gravação');
  await fireEvent.click(start);
  await fireEvent.click(screen.getByRole('button', { name: 'Retomar' }));
  expect(invoke).toHaveBeenCalledWith('set_extra_relief', { on: true });
  expect((await screen.findByRole('alert')).textContent).toContain('falha de gravação');
  expect(start.textContent).toContain('Retomar');
});
