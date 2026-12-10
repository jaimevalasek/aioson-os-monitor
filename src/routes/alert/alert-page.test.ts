// AC-PG-21, AC-PG-22, AC-PG-34: a janela de aviso da emergência mostra "Encerrando {comando} em
// {projeto} em N s" contando até o prazo do núcleo, "Cancelar" e "Encerrar agora" só chamam o núcleo,
// e a barra da contagem fica estática com movimento reduzido.
import { readFileSync } from 'node:fs';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { invoke } from '@tauri-apps/api/core';
import { applyLanguage } from '$lib/i18n.svelte';
import { pressureView, type CountdownView } from '$lib/pressure';
import { emergency, view } from '$lib/pressure.fixtures';
import AlertPage from './+page.svelte';

const NOW = 1_800_000_000_000;

function countdown(overrides: Partial<CountdownView> = {}): CountdownView {
  return {
    kind: 'memory',
    target: {
      tree: { id: '200-1', label: 'playwright test', project: 'aioson-os-monitor' },
      process: null,
      memoryBytes: 3.1 * 1024 ** 3,
      growthMbPerMin: 210,
      origin: 'claude · sessão do aioson-os-monitor',
      originKind: 'agent',
    },
    startedAtMs: NOW,
    deadlineMs: NOW + 15_000,
    ...overrides,
  };
}

function firing(overrides: Partial<CountdownView> = {}, memoryPct = 96) {
  const base = view({ memoryState: 'emergency', emergency: emergency({ kind: 'memory', countdown: countdown(overrides) }) });
  pressureView.set({ ...base, sample: { ...base.sample!, memoryPct, cpuPct: 99 } });
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date', 'setInterval', 'clearInterval'] });
  vi.setSystemTime(NOW);
  vi.mocked(invoke).mockClear();
  pressureView.set(null);
});

afterEach(() => vi.useRealTimers());

describe('AC-PG-21 emergency alert window', () => {
  it('shows "Encerrando playwright test em aioson-os-monitor em 15 s" and that the session will be told', () => {
    firing();
    render(AlertPage);
    expect(screen.getByText('Memória em 96%. Emergência.')).toBeTruthy();
    const body = document.querySelector('[data-aioson-id="alert-countdown"]')!;
    expect(body.textContent?.replace(/\s+/g, ' ').trim()).toBe(
      'Encerrando playwright test em aioson-os-monitor em 15 s. A sessão que o iniciou será avisada.',
    );
    expect(screen.getByRole('alertdialog')).toBeTruthy();
  });

  it('counts down from the core deadline, not from when the window opened', async () => {
    firing({ deadlineMs: NOW + 9_000 });
    render(AlertPage);
    expect(document.querySelector('[data-aioson-id="alert-seconds"]')?.textContent).toBe('9');
    await vi.advanceTimersByTimeAsync(4_000);
    expect(document.querySelector('[data-aioson-id="alert-seconds"]')?.textContent).toBe('5');
    await vi.advanceTimersByTimeAsync(10_000);
    expect(document.querySelector('[data-aioson-id="alert-seconds"]')?.textContent).toBe('0');
    expect(invoke).not.toHaveBeenCalled();
  });

  it('a runaway CPU process is named with the CPU headline and no session line for terminal work', () => {
    firing({ kind: 'cpu', target: { ...countdown().target, process: 'node', origin: 'terminal do Play', originKind: 'terminal' } });
    render(AlertPage);
    expect(screen.getByText('CPU em 99%. Emergência.')).toBeTruthy();
    const body = document.querySelector('[data-aioson-id="alert-countdown"]')!;
    expect(body.textContent?.replace(/\s+/g, ' ').trim()).toBe('Encerrando node em aioson-os-monitor em 15 s.');
  });

  it('"Encerrar agora" asks the core to check and kill now', async () => {
    firing();
    render(AlertPage);
    await fireEvent.click(screen.getByRole('button', { name: 'Encerrar agora' }));
    expect(invoke).toHaveBeenCalledWith('kill_emergency_now');
    expect(invoke).toHaveBeenCalledTimes(1);
  });

  it('shows why nothing was killed when the core refuses', async () => {
    vi.mocked(invoke).mockRejectedValueOnce('Nada foi encerrado: o alvo mudou ou já terminou.');
    firing();
    render(AlertPage);
    await fireEvent.click(screen.getByRole('button', { name: 'Encerrar agora' }));
    await waitFor(() => expect(screen.getByRole('status').textContent).toBe('Nada foi encerrado: o alvo mudou ou já terminou.'));
  });

  it('without a countdown says there is no emergency now', () => {
    pressureView.set(view());
    render(AlertPage);
    expect(screen.getByText('Nenhuma emergência agora.')).toBeTruthy();
    expect(screen.queryByRole('button')).toBeNull();
  });
});

describe('AC-PG-22 "Cancelar" in the alert window', () => {
  it('"Cancelar" only calls the core cancel, never the kill', async () => {
    firing();
    render(AlertPage);
    await fireEvent.click(screen.getByRole('button', { name: 'Cancelar' }));
    expect(invoke).toHaveBeenCalledWith('cancel_emergency');
    expect(invoke).not.toHaveBeenCalledWith('kill_emergency_now');
  });

  it('Esc cancels too', async () => {
    firing();
    render(AlertPage);
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(invoke).toHaveBeenCalledWith('cancel_emergency');
  });
});

describe('AC-PG-34 countdown motion', () => {
  it('the countdown bar is decorative and static with prefers-reduced-motion', () => {
    firing();
    render(AlertPage);
    expect(document.querySelector('.countdown')?.getAttribute('aria-hidden')).toBe('true');
    const css = readFileSync('src/lib/styles/pressure.css', 'utf8');
    expect(css).toMatch(/@media \(prefers-reduced-motion: reduce\) \{\s*\.countdown span \{ animation: none;/);
  });
});

describe('AC-app-i18n-17 the alert decides by the origin code', () => {
  it('an agent session named in English is still told', () => {
    firing({ target: { ...countdown().target, origin: 'claude · session of aioson-os-monitor', originKind: 'agent' } });
    render(AlertPage);
    const body = document.querySelector('[data-aioson-id="alert-countdown"]')!;
    expect(body.textContent?.replace(/\s+/g, ' ').trim()).toBe(
      'Encerrando playwright test em aioson-os-monitor em 15 s. A sessão que o iniciou será avisada.',
    );
  });

  it('a Play terminal whose text mentions "sessão" gets no session line', () => {
    firing({ target: { ...countdown().target, origin: 'terminal do Play (sessão 2)', originKind: 'terminal' } });
    render(AlertPage);
    const body = document.querySelector('[data-aioson-id="alert-countdown"]')!;
    expect(body.textContent?.replace(/\s+/g, ' ').trim()).toBe('Encerrando playwright test em aioson-os-monitor em 15 s.');
  });
});

describe('AC-app-i18n-06 the emergency alert window in English', () => {
  afterEach(() => applyLanguage('pt-BR'));

  it('headline, countdown, session line and buttons are in English', () => {
    applyLanguage('en');
    firing({ target: { ...countdown().target, origin: 'claude · session of aioson-os-monitor', originKind: 'agent' } });
    render(AlertPage);
    expect(screen.getByText('Memory at 96%. Emergency.')).toBeTruthy();
    expect(screen.getByText('Aioson OS Monitor · emergency')).toBeTruthy();
    const body = document.querySelector('[data-aioson-id="alert-countdown"]')!;
    expect(body.textContent?.replace(/\s+/g, ' ').trim()).toBe(
      'Killing playwright test in aioson-os-monitor in 15 s. The session that started it will be told.',
    );
    expect(screen.getByRole('button', { name: 'Cancel' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Kill now' })).toBeTruthy();
  });

  it('the CPU headline and the no-emergency state are in English', () => {
    applyLanguage('en');
    firing({ kind: 'cpu', target: { ...countdown().target, process: 'node', originKind: 'terminal' } });
    const { unmount } = render(AlertPage);
    expect(screen.getByText('CPU at 99%. Emergency.')).toBeTruthy();
    unmount();
    pressureView.set(view());
    render(AlertPage);
    expect(screen.getByText('No emergency right now.')).toBeTruthy();
    expect(screen.getByText('The countdown ended or was cancelled. See Health for what happened.')).toBeTruthy();
  });
});
