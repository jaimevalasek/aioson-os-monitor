// AC-PG-54 e AC-PG-55: os textos de "nada sai sem você" com a limpeza automática ligada e
// desligada, o último lote automático e os incertos esperando revisão.
import { describe, expect, it } from 'vitest';
import { get } from 'svelte/store';
import type { Candidate } from './api';
import {
  autoBatchLine,
  autoCleanHelp,
  autoCleanOn,
  autoCleanWaiting,
  autoCleanWidgetNote,
  historyHref,
  lastAutoBatch,
  reviewContext,
  reviewSafetyNote,
  settingsSafety,
  uncertainWaiting,
  unprotectConsequence,
} from './auto-clean';
import { AWAY_CAN } from './away';
import { batch, batchItem } from './batch.fixtures';
import { pressureView } from './pressure';
import { view } from './pressure.fixtures';

const GB = 1024 ** 3;

describe('auto-clean texts', () => {
  it("AC-PG-54 with auto-clean on, the review, settings and unprotect texts name the regenerable exception", () => {
    expect(reviewContext(true)).toBe('revisão · só o regenerável livre sai sozinho');
    expect(reviewSafetyNote(true)).toContain('Só o regenerável que nada está usando sai sozinho');
    expect(settingsSafety(true)).toContain('exceto o regenerável livre na limpeza automática');
    expect(unprotectConsequence(true)).toContain('Só o regenerável livre sai sozinho no aviso de disco');
    for (const text of [reviewContext(true), reviewSafetyNote(true), settingsSafety(true), unprotectConsequence(true)]) {
      expect(text).not.toMatch(/nada sai sem você|Nada sai do C: sem a sua confirmação|Nada é apagado sem você/);
    }
  });

  it('AC-PG-54 with auto-clean off, the current texts come back unchanged', () => {
    expect(reviewContext(false)).toBe('revisão · nada sai sem você');
    expect(reviewSafetyNote(false)).toBe('Nada sai do C: sem a sua confirmação.');
    expect(settingsSafety(false)).toBe(
      'Tudo aqui é seu. As regras de segurança (nada sai sem confirmação, a IA nunca apaga) não têm chave para desligar.',
    );
    expect(unprotectConsequence(false)).toBe(
      'Itens nesse caminho voltam a aparecer na revisão com a categoria da regra. Nada é apagado sem você confirmar um lote, e dá para proteger de novo.',
    );
  });

  it('AC-PG-54 the switch state follows the pressure reading, on by default before the first one', () => {
    pressureView.set(null);
    expect(get(autoCleanOn)).toBe(true);
    pressureView.set(view({ autoClean: { enabled: false, waiting: null } }));
    expect(get(autoCleanOn)).toBe(false);
    pressureView.set(view({ autoClean: { enabled: true, waiting: 'esperando a pressão de memória e CPU passar' } }));
    expect(get(autoCleanOn)).toBe(true);
    expect(get(autoCleanWaiting)).toBe('esperando a pressão de memória e CPU passar');
    pressureView.set(null);
  });

  it("AC-PG-51 the switch help says it works in both modes from the disk warning", () => {
    expect(autoCleanHelp(15)).toBe('Nos dois modos. Começa no aviso de 15 GB. Incertos e protegidos continuam com você.');
    expect(autoCleanHelp(null)).toBe('Nos dois modos. Começa no aviso de disco. Incertos e protegidos continuam com você.');
  });

  it("PROM-007 the away modal lists 'Apagar só o lixo regenerável do C:.' among what the app may do", () => {
    expect(AWAY_CAN).toContain('Apagar só o lixo regenerável do C:.');
  });
});

describe('auto-clean widget data', () => {
  it('AC-PG-55 the last automatic batch is the newest automatic one, never a confirmed one', () => {
    const manual = batch({ id: 'm1', origin: 'manual' });
    const oldAuto = batch({ id: 'a0', origin: 'automatic' });
    const newAuto = batch({ id: 'a1', origin: 'automatic' });
    expect(lastAutoBatch([manual, newAuto, oldAuto])?.id).toBe('a1');
    expect(lastAutoBatch([manual, batch({ id: 'legacy', origin: undefined })])).toBeNull();
    expect(historyHref(newAuto)).toBe('/history?batch=a1');
  });

  it('AC-PG-55 the line shows when and how many items left', () => {
    const at = new Date(2026, 11, 5, 2, 14).getTime();
    const auto = batch({
      origin: 'automatic',
      finishedAtMs: at,
      items: [batchItem({ candidateId: 'a' }), batchItem({ candidateId: 'b' }), batchItem({ candidateId: 'c', status: 'skipped' })],
    });
    expect(autoBatchLine(auto, at + 60_000)).toBe('hoje 02:14 · 2 itens');
  });

  it('AC-PG-55 the widget note says on, off or what the cleanup waits for', () => {
    expect(autoCleanWidgetNote(true, 15, null)).toBe('Ligada nos dois modos. Começa no aviso de 15 GB e espera a pressão de memória passar.');
    expect(autoCleanWidgetNote(true, 15, 'esperando a revisão da IA')).toBe('Ligada, esperando a revisão da IA.');
    expect(autoCleanWidgetNote(false, 15, null)).toBe('Desligada: nada sai sem a sua confirmação.');
  });

  it("AC-PG-55 'o que precisa de você' counts only the uncertain items", () => {
    const candidates = [
      { category: 'uncertain', sizeBytes: GB },
      { category: 'uncertain', sizeBytes: 2 * GB },
      { category: 'regenerable', sizeBytes: 5 * GB },
      { category: 'protected', sizeBytes: 7 * GB },
    ] as Candidate[];
    expect(uncertainWaiting(candidates)).toEqual({ count: 2, bytes: 3 * GB });
  });
});
