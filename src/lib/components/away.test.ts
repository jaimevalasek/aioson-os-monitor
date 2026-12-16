// AC-PG-35, AC-PG-37, AC-PG-38, AC-PG-30 e AC-PG-33 (estado ausente) na tela: o modal de ligar, a
// faixa, o resumo da volta, o painel da Saúde, a bandeja e a navegação; e "Antes da última parada"
// na Saúde (AC-PG-49).
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/health') } }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => undefined), isTauri: () => false }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { invoke } from '@tauri-apps/api/core';
import { get } from 'svelte/store';
import { formatClock } from '$lib/format';
import { awayModalOpen, lastStop, type AwayReport, type AwayView } from '$lib/away';
import { pressureView } from '$lib/pressure';
import { view } from '$lib/pressure.fixtures';
import AppNav from './AppNav.svelte';
import AwayBanner from './AwayBanner.svelte';
import AwayModal from './AwayModal.svelte';
import AwayReturnModal from './AwayReturnModal.svelte';
import HealthPage from '../../routes/health/+page.svelte';
import TrayPage from '../../routes/tray/+page.svelte';

const NOW = new Date(2026, 11, 3, 23, 30).getTime();
const HOUR = 3_600_000;

function away(overrides: Partial<AwayView> = {}): AwayView {
  return { on: true, startedAtMs: NOW, duration: 'hours8', untilMs: NOW + 8 * HOUR, endedAtMs: null, endedBy: null, returnedAtMs: null, ...overrides };
}

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockResolvedValue(undefined);
  pressureView.set(null);
  awayModalOpen.set(false);
  lastStop.set(null);
});

describe('AC-PG-35 "Ligar o modo ausente"', () => {
  it('offers 2 h, 4 h, 8 h and "até eu voltar", what the app can and cannot do, and turns on only on confirm', async () => {
    const onConfirm = vi.fn();
    const onCancel = vi.fn();
    render(AwayModal, { startWithWindows: true, nowMs: NOW, onConfirm, onCancel });
    const dialog = screen.getByRole('dialog', { name: 'Ligar o modo ausente' });
    const radios = within(dialog).getAllByRole('radio');
    expect(radios.map((r) => r.textContent)).toEqual(['2 h', '4 h', '8 h', 'até eu voltar']);
    expect(within(dialog).getByText(`Fica ligado até ${formatClock(NOW + 8 * HOUR)}.`)).toBeTruthy();
    expect(within(dialog).getByText('Encerrar órfãos, dev servers esquecidos e duplicados.')).toBeTruthy();
    expect(within(dialog).getByText(/Nunca: o Play, bancos, CLIs de agente/)).toBeTruthy();
    expect(within(dialog).queryByText(/início com o Windows está desligado/)).toBeNull();

    await fireEvent.click(within(dialog).getByRole('radio', { name: '2 h' }));
    expect(within(dialog).getByRole('radio', { name: '2 h' }).getAttribute('aria-checked')).toBe('true');
    expect(within(dialog).getByText(`Fica ligado até ${formatClock(NOW + 2 * HOUR)}.`)).toBeTruthy();
    expect(onConfirm).not.toHaveBeenCalled();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Ligar modo ausente' }));
    expect(onConfirm).toHaveBeenCalledWith('hours2');

    await fireEvent.click(within(dialog).getByRole('radio', { name: 'até eu voltar' }));
    expect(within(dialog).getByText('Fica ligado até você voltar e desligar.')).toBeTruthy();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(onCancel).toHaveBeenCalled();
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it('BR-27 warns when start with Windows is off', () => {
    render(AwayModal, { startWithWindows: false, nowMs: NOW, onConfirm: vi.fn(), onCancel: vi.fn() });
    expect(screen.getByText(/O início com o Windows está desligado: se o Windows reiniciar, o modo ausente só volta/)).toBeTruthy();
  });

  it('the banner says "Modo ausente até HH:MM" and "Desligar" turns it off (AC-PG-37)', async () => {
    const onTurnOff = vi.fn();
    render(AwayBanner, { away: away(), onTurnOff });
    expect(screen.getByRole('status').textContent).toContain(`Modo ausente até ${formatClock(NOW + 8 * HOUR)}.`);
    await fireEvent.click(screen.getByRole('button', { name: 'Desligar' }));
    expect(onTurnOff).toHaveBeenCalled();
  });

  it('"até eu voltar" reads "Modo ausente até você voltar"', () => {
    render(AwayBanner, { away: away({ duration: 'untilReturn', untilMs: null }), onTurnOff: vi.fn() });
    expect(screen.getByRole('status').textContent).toContain('Modo ausente até você voltar.');
  });

  it('the navigation marks "Saúde" as away in gold', () => {
    render(AppNav, { intervalSecs: 60, healthBadge: '93%', isAway: true });
    expect(document.querySelector('[data-aioson-id="nav-health-away"]')?.textContent).toBe('ausente');
    expect(document.querySelector('[data-aioson-id="nav-health-badge"]'), '"ausente" wins over the critical memory, as in the prototype').toBeNull();
  });
});

describe('AC-PG-38 "Enquanto você estava fora"', () => {
  const report: AwayReport = {
    session: { startedAtMs: NOW, duration: 'hours8', untilMs: NOW + 8 * HOUR, endedAtMs: null, endedBy: null, episodes: 2, stops: [] },
    periodEndMs: NOW + HOUR,
    rows: [
      { atMs: NOW + 60_000, action: 'brake', tree: 'cargo build', project: 'p', treeId: '1', metric: 'memory', thresholdPct: 90, mode: 'away', decidedBy: 'rule', memoryBeforePct: 91, cpuBeforePct: 50, memoryAfterPct: 80, cpuAfterPct: 40, reason: null },
      { atMs: NOW + 120_000, action: 'killRefused', tree: 'vite', project: 'site', treeId: '2', metric: null, thresholdPct: null, mode: 'away', decidedBy: 'rule', memoryBeforePct: 92, cpuBeforePct: 50, memoryAfterPct: 90, cpuAfterPct: 40, reason: 'acesso negado' },
    ],
    memoryFreedBytes: 0,
    diskFreedBytes: 0,
    stops: [],
    crashes: 0,
    notices: [],
    pendingCount: 1,
    uncertain: null,
    lastStop: null,
  };

  it('shows episodes, actions, crashes and pending with "Ver relatório", "Manter ligado" and "Desligar"', async () => {
    const onReport = vi.fn();
    const onKeep = vi.fn();
    const onTurnOff = vi.fn();
    render(AwayReturnModal, { away: away({ returnedAtMs: NOW + HOUR }), report, onReport, onKeep, onTurnOff });
    const dialog = screen.getByRole('dialog', { name: 'Enquanto você estava fora' });
    expect(within(dialog).getByText(`Desde ${formatClock(NOW)}. Desligar o modo ausente agora?`)).toBeTruthy();
    const rows = [...dialog.querySelectorAll('.m-row')].map((r) => r.textContent?.replace(/\s+/g, ' ').trim());
    expect(rows).toEqual(['Episódios2', 'Ações do app2', 'Travamentos0', 'Esperando você1 pendência']);
    expect(within(dialog).getByRole('link', { name: 'Ver relatório' }).getAttribute('href')).toBe('/health/report');
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Manter ligado' }));
    expect(onKeep).toHaveBeenCalled();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Desligar' }));
    expect(onTurnOff).toHaveBeenCalled();
    await fireEvent.click(within(dialog).getByRole('link', { name: 'Ver relatório' }));
    expect(onReport).toHaveBeenCalled();
  });
});

describe('AC-PG-33 away state on Saúde, AC-PG-30 tray, AC-PG-49 last stop', () => {
  it('Saúde shows the away panel with "Desligar"; off, "Estou saindo…" opens the modal', async () => {
    pressureView.set(view({ awayMode: true, away: away() }));
    const { unmount } = render(HealthPage);
    const panel = document.querySelector('[data-aioson-id="away-panel"]') as HTMLElement;
    expect(panel.getAttribute('data-on')).toBe('true');
    expect(within(panel).getByText('modo ausente · ligado')).toBeTruthy();
    expect(within(panel).getByText(new RegExp(`Até ${formatClock(NOW + 8 * HOUR)} \\(8 h\\), ligado desde ${formatClock(NOW)}`))).toBeTruthy();
    await fireEvent.click(within(panel).getByRole('button', { name: 'Desligar' }));
    expect(invoke).toHaveBeenCalledWith('turn_off_away');
    unmount();

    pressureView.set(view({ away: away({ on: false, endedAtMs: NOW + HOUR, endedBy: 'owner' }) }));
    render(HealthPage);
    const off = document.querySelector('[data-aioson-id="away-panel"]') as HTMLElement;
    expect(off.getAttribute('data-on')).toBe('false');
    expect(within(off).getByRole('link', { name: 'Último relatório' })).toBeTruthy();
    await fireEvent.click(within(off).getByRole('button', { name: 'Estou saindo…' }));
    expect(get(awayModalOpen)).toBe(true);
  });

  it('the tray shows "ausente até HH:MM" and turns it off; off, "Estou saindo…" opens the main window modal', async () => {
    pressureView.set(view({ awayMode: true, away: away() }));
    const { unmount } = render(TrayPage);
    expect(document.querySelector('[data-aioson-id="tray-away"]')?.textContent).toContain(`ausente até ${formatClock(NOW + 8 * HOUR)}`);
    await fireEvent.click(screen.getByRole('button', { name: 'Desligar modo ausente' }));
    expect(invoke).toHaveBeenCalledWith('turn_off_away');
    unmount();

    pressureView.set(view());
    render(TrayPage);
    expect(document.querySelector('[data-aioson-id="tray-away"]')).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Estou saindo…' }));
    expect(invoke).toHaveBeenCalledWith('open_main_window', { route: '/health?away=open' });
  });

  it('Saúde shows "Antes da última parada" after an unexpected stop', () => {
    const samples = [70, 80, 93].map((memoryPct, i) => ({ atMs: NOW - (2 - i) * 60_000, memoryPct, cpuPct: 50, top: [] }));
    lastStop.set({ stoppedAtMs: NOW, detectedAtMs: NOW + 60_000, kind: 'app', samples, peak: { ...samples[2], top: [{ label: 'playwright test · aioson-os-monitor', memoryBytes: 3 * 1024 ** 3 }] } });
    pressureView.set(view());
    render(HealthPage);
    const panel = document.querySelector('[data-aioson-id="last-stop"]') as HTMLElement;
    expect(within(panel).getByText(new RegExp(`O Aioson OS Monitor parou às ${formatClock(NOW)} sem fechar normalmente. Nos 10 minutos antes, a memória foi de 70% a 93%`))).toBeTruthy();
    expect(within(panel).getByText('playwright test · aioson-os-monitor 3,0 GB')).toBeTruthy();
  });
});
