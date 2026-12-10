// AC-PG-39 e AC-PG-49 na tela: o relatório da ausência com ações (período, resumo, linha do tempo
// com hora, degrau, alvo, motivo e resultado, avisos, pendências e "Antes da última parada") e vazio
// ("Nada aconteceu enquanto você estava fora.").
import { render, screen, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/health/report') } }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { invoke } from '@tauri-apps/api/core';
import { formatClock } from '$lib/format';
import type { AuditRow, AwayReport, LastStop } from '$lib/away';
import ReportPage from './+page.svelte';

const GB = 1024 ** 3;
const T0 = new Date(2026, 11, 3, 23, 10).getTime();
const HOUR = 3_600_000;

function row(atMs: number, overrides: Partial<AuditRow>): AuditRow {
  return {
    atMs,
    action: 'brake',
    tree: 'cargo build',
    project: 'aioson-play',
    treeId: '100-1',
    metric: 'memory',
    thresholdPct: 90,
    mode: 'away',
    decidedBy: 'rule',
    memoryBeforePct: 91,
    cpuBeforePct: 60,
    memoryAfterPct: 74,
    cpuAfterPct: 40,
    reason: null,
    ...overrides,
  };
}

function lastStop(): LastStop {
  const samples = Array.from({ length: 5 }, (_, i) => ({ atMs: T0 + 4 * HOUR + i * 120_000, memoryPct: 70 + i * 6, cpuPct: 60, top: [] }));
  const peak = { atMs: samples[4].atMs, memoryPct: 94, cpuPct: 90, top: [{ label: 'cargo build · aioson-play', memoryBytes: 9.4 * GB }] };
  return { stoppedAtMs: samples[4].atMs, detectedAtMs: samples[4].atMs + 120_000, kind: 'windows', samples, peak };
}

function report(overrides: Partial<AwayReport> = {}): AwayReport {
  return {
    session: { startedAtMs: T0, duration: 'hours8', untilMs: T0 + 8 * HOUR, endedAtMs: T0 + 8 * HOUR, endedBy: 'duration', episodes: 3, stops: [] },
    periodEndMs: T0 + 8 * HOUR,
    rows: [],
    memoryFreedBytes: 0,
    diskFreedBytes: 0,
    stops: [],
    crashes: 0,
    notices: [],
    pendingCount: 0,
    uncertain: null,
    lastStop: null,
    ...overrides,
  };
}

function withActions(): AwayReport {
  const stop = lastStop();
  return report({
    rows: [
      row(T0 + 32 * 60_000, { action: 'brake' }),
      row(T0 + 2 * HOUR, { action: 'pause', tree: 'cargo test', project: 'aioson-os-monitor', memoryBeforePct: 93, reason: 'até cargo build em aioson-play terminar' }),
      row(T0 + 3 * HOUR, { action: 'kill', tree: 'npm run dev', reason: 'órfão: o pai terminou há 2 h', staleKind: 'orphan', freedBytes: 0.5 * GB }),
      row(T0 + 5 * HOUR, { action: 'emergencyKill', tree: 'playwright test', project: 'aioson-os-monitor', memoryBeforePct: 96, memoryAfterPct: 78, freedBytes: 5.2 * GB }),
      row(T0 + 5 * HOUR + 60_000, { action: 'killRefused', tree: 'vite', project: 'site', reason: 'o Windows recusou: acesso negado' }),
    ],
    memoryFreedBytes: 5.7 * GB,
    stops: [{ stoppedAtMs: stop.stoppedAtMs, resumedAtMs: stop.detectedAtMs, kind: 'windows', peakMemoryPct: 94 }],
    notices: [
      {
        id: 'n1',
        createdAtMs: T0 + 5 * HOUR,
        cli: 'codex',
        treeId: '200-1',
        tree: 'playwright test',
        project: 'aioson-os-monitor',
        action: 'killed',
        text: 'O Aioson OS Monitor encerrou playwright test em aioson-os-monitor às 04:10.',
        state: 'delivered',
        deliveredAtMs: T0 + 5 * HOUR + 30_000,
        reason: null,
      },
    ],
    pendingCount: 1,
    uncertain: { count: 3, bytes: 2.1 * GB },
    lastStop: stop,
  });
}

beforeEach(() => {
  vi.mocked(invoke).mockReset();
});

describe('AC-PG-39 absence report', () => {
  it('lists the period, summary and the timeline with time, step, target, reason and result', async () => {
    vi.mocked(invoke).mockResolvedValue(withActions());
    render(ReportPage);
    const timeline = await screen.findByRole('table');
    expect(invoke).toHaveBeenCalledWith('get_away_report');
    expect(screen.getByText(/terminou no fim marcado/)).toBeTruthy();
    expect(screen.getByText(/8 h · terminou/)).toBeTruthy();

    const summary = document.querySelector('[data-aioson-id="report-summary"]') as HTMLElement;
    expect(within(summary).getByText('3')).toBeTruthy();
    expect(within(summary).getByText('5')).toBeTruthy();
    expect(within(summary).getByText('5,7 GB')).toBeTruthy();
    expect(within(summary).getByText('0', { selector: 'b.ok-ink' })).toBeTruthy();

    const rows = within(timeline).getAllByRole('row').slice(1);
    expect(rows).toHaveLength(6);
    const first = within(rows[0]);
    expect(first.getByText(formatClock(T0 + 32 * 60_000))).toBeTruthy();
    expect(first.getByText('degrau 1')).toBeTruthy();
    expect(first.getByText('Freio')).toBeTruthy();
    expect(first.getByText('cargo build · aioson-play')).toBeTruthy();
    expect(first.getByText('memória em 91%')).toBeTruthy();
    expect(within(rows[1]).getByText('até cargo build em aioson-play terminar')).toBeTruthy();
    expect(within(rows[2]).getByText('Órfão encerrado')).toBeTruthy();
    expect(within(rows[2]).getByText('0,5 GB devolvidos')).toBeTruthy();
    expect(within(rows[3]).getByText('Reinício do Windows')).toBeTruthy();
    expect(within(rows[3]).getByText(/o modo ausente voltou ligado às/)).toBeTruthy();
    expect(within(rows[4]).getByText('degrau 4')).toBeTruthy();
    expect(within(rows[4]).getByText('5,2 GB devolvidos (memória em 78% depois)')).toBeTruthy();
    expect(rows[5].getAttribute('data-problem')).toBe('true');
  });

  it('shows the session notice, the pending items and the flight recorder before the last stop', async () => {
    vi.mocked(invoke).mockResolvedValue(withActions());
    render(ReportPage);
    const notice = await screen.findByText(/aviso para Codex/);
    expect(notice.textContent).toContain('entregue a Codex às');
    const pending = document.querySelector('[data-aioson-id="report-pending"]') as HTMLElement;
    expect(within(pending).getByText('Encerramento recusado: vite · site')).toBeTruthy();
    expect(within(pending).getByText('3 itens incertos no C:')).toBeTruthy();
    expect(within(pending).getByText('2,1 GB que o app não apaga sozinho.')).toBeTruthy();
    expect(within(pending).getByRole('link', { name: 'Revisar a lista' }).getAttribute('href')).toBe('/review');
    const recorder = document.querySelector('[data-aioson-id="last-stop"]') as HTMLElement;
    expect(within(recorder).getByRole('heading', { name: 'Antes da última parada' })).toBeTruthy();
    expect(within(recorder).getByText(/O Windows reiniciou depois das/)).toBeTruthy();
    expect(within(recorder).getByText('cargo build · aioson-play 9,4 GB')).toBeTruthy();
    expect(recorder.querySelector('polyline.r-mem')?.getAttribute('points')?.split(' ')).toHaveLength(5);
  });

  it('without actions says "Nada aconteceu enquanto você estava fora."', async () => {
    vi.mocked(invoke).mockResolvedValue(report());
    render(ReportPage);
    expect(await screen.findByText('Nada aconteceu enquanto você estava fora.')).toBeTruthy();
    expect(screen.queryByRole('table')).toBeNull();
    expect(document.querySelector('.home-grid')?.getAttribute('data-state')).toBe('empty');
  });

  it('never away invites to turn it on, and a read error offers "Tentar de novo"', async () => {
    vi.mocked(invoke).mockResolvedValueOnce(report({ session: null, periodEndMs: null }));
    render(ReportPage);
    expect(await screen.findByText('Nenhuma ausência ainda.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Estou saindo…' })).toBeTruthy();
  });

  it('a failed read shows the reason and retries', async () => {
    vi.mocked(invoke).mockRejectedValueOnce('o log de auditoria está bloqueado').mockResolvedValueOnce(report());
    render(ReportPage);
    expect(await screen.findByText('Não deu para ler o relatório.')).toBeTruthy();
    screen.getByRole('button', { name: 'Tentar de novo' }).click();
    expect(await screen.findByText('Nada aconteceu enquanto você estava fora.')).toBeTruthy();
  });
});
