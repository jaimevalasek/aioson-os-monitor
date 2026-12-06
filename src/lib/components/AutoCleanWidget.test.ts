// AC-PG-55: o widget da limpeza automática reage a um lote novo, leva ao Histórico filtrado nele e
// tem "Configurar"; sem nenhum, "Nenhuma limpeza automática ainda.".
import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { batch, batchItem } from '../batch.fixtures';
import AutoCleanWidget from './AutoCleanWidget.svelte';

const GB = 1024 ** 3;

describe('AutoCleanWidget', () => {
  it("AC-PG-55 shows 'Nenhuma limpeza automática ainda.' and then reacts to a new automatic batch", async () => {
    const at = new Date(2026, 11, 5, 2, 14).getTime();
    const props = { batches: [batch({ id: 'manual-1', origin: 'manual' as const })], nowMs: at + 60_000, isOn: true, warningGb: 15, waiting: null };
    const { rerender } = render(AutoCleanWidget, { props });
    expect(screen.getByText('Nenhuma limpeza automática ainda.')).toBeTruthy();
    expect(screen.getByText('Configurar').getAttribute('href')).toBe('/settings/pressure#sec-automatico');
    expect(document.querySelector('[data-aioson-id="widget-autoclean"]')?.getAttribute('data-state')).toBe('empty');

    const auto = batch({
      id: 'auto-7',
      origin: 'automatic',
      finishedAtMs: at,
      freedBytes: 3.2 * GB,
      items: [batchItem({ candidateId: 'a' }), batchItem({ candidateId: 'b' })],
    });
    await rerender({ ...props, batches: [auto, ...props.batches] });
    expect(screen.queryByText('Nenhuma limpeza automática ainda.')).toBeNull();
    expect(screen.getByText('3,2 GB')).toBeTruthy();
    expect(screen.getByText('hoje 02:14 · 2 itens')).toBeTruthy();
    expect(screen.getByText('Ver no Histórico').closest('a')?.getAttribute('href')).toBe('/history?batch=auto-7');
    expect(document.querySelector('[data-aioson-id="autoclean-last"]')?.getAttribute('href')).toBe('/history?batch=auto-7');
    expect(screen.getByText('Configurar')).toBeTruthy();
  });

  it('AC-PG-55 the note follows the switch and the wait', async () => {
    const props = { batches: [], nowMs: 0, isOn: true, warningGb: 15, waiting: 'esperando a pressão de memória e CPU passar' };
    const { rerender } = render(AutoCleanWidget, { props });
    expect(screen.getByText('Ligada, esperando a pressão de memória e CPU passar.')).toBeTruthy();
    await rerender({ ...props, isOn: false, waiting: null });
    expect(screen.getByText('Desligada: nada sai sem a sua confirmação.')).toBeTruthy();
  });
});
