import { describe, expect, it } from 'vitest';
import type { QuarantineItem, QuarantineView, RestoreReport } from './api';
import {
  daysLeft,
  driveLabel,
  expiryText,
  expiryTone,
  purgeConsequence,
  purgeTitle,
  quarantineSummary,
  restoreConsequence,
  restoreMessage,
  restoreTitle,
} from './quarantine';

const DAY_MS = 24 * 60 * 60 * 1000;
const GB = 1024 ** 3;
/** Meio-dia local de 04/12/2026: os dias de calendário não dependem do fuso da máquina. */
const NOW = new Date(2026, 11, 4, 12, 0, 0).getTime();
const HOUR_MS = 60 * 60 * 1000;

function item(overrides: Partial<QuarantineItem> = {}): QuarantineItem {
  return {
    id: 'b1-0',
    batchId: 'b1',
    rule: 'codex-sessions',
    path: String.raw`C:\Users\dev\.codex\sessions`,
    label: 'mais de 30 dias',
    root: String.raw`D:\CleanDev\quarantine`,
    sizeBytes: 1.22 * GB,
    movedAtMs: NOW - DAY_MS,
    expiresAtMs: NOW + 6 * DAY_MS,
    state: 'active',
    note: null,
    conflicts: [],
    isAvailable: true,
    ...overrides,
  };
}

function view(items: QuarantineItem[]): QuarantineView {
  return { dir: String.raw`D:\CleanDev\quarantine`, retentionDays: 7, items, unavailableDrive: null, blocked: null };
}

describe('quarantine texts', () => {
  it('AC-34 the expiry chip counts calendar days to the date fixed in the batch', () => {
    expect(daysLeft(NOW + 6 * DAY_MS, NOW)).toBe(6);
    expect(daysLeft(NOW + 7 * DAY_MS, NOW + 1), 'moved now with 7 days of retention reads 7 even a few ms later').toBe(7);
    expect(daysLeft(NOW + 7 * DAY_MS, NOW - 500), 'a screen clock up to a second behind the move still reads 7').toBe(7);
    expect(daysLeft(NOW + 6 * HOUR_MS, NOW), 'later today').toBe(0);
    expect(daysLeft(NOW + 13 * HOUR_MS, NOW), 'after midnight').toBe(1);
    expect(daysLeft(NOW - DAY_MS, NOW)).toBe(0);
    expect(expiryText(item(), NOW)).toBe('em 6 dias');
    expect(expiryTone(item(), NOW)).toBe('');
    expect(expiryText(item({ expiresAtMs: NOW + DAY_MS }), NOW)).toBe('em 1 dia');
    expect(expiryTone(item({ expiresAtMs: NOW + 2 * DAY_MS }), NOW)).toBe('warn');
    expect(expiryText(item({ expiresAtMs: NOW - 1 }), NOW)).toBe('hoje');
  });

  it("RULE-06 a held item reads 'não expira'", () => {
    expect(expiryText(item({ state: 'held' }), NOW)).toBe('não expira');
    expect(expiryTone(item({ state: 'held' }), NOW)).toBe('crit');
  });

  it('AC-37 an expired item on a missing drive waits for the drive', () => {
    expect(expiryText(item({ expiresAtMs: NOW - DAY_MS, isAvailable: false }), NOW)).toBe('vencido · espera o D:');
    expect(driveLabel(String.raw`e:\CleanDev`)).toBe('E:');
  });

  it("AC-35 AC-36 AC-56 the restore and purge modals name the action, the object and whether it can be undone", () => {
    expect(restoreTitle(item())).toBe('Restaurar sessions para o C:?');
    expect(restoreConsequence(item())).toBe(
      String.raw`O item volta para C:\Users\dev\.codex\sessions e ocupa de novo 1,2 GB no C:. Se já existir algo nesse caminho, nada é sobrescrito.`,
    );
    expect(purgeTitle(item())).toBe('Apagar sessions de vez?');
    expect(purgeConsequence(item(), NOW)).toBe('Sai do D: agora, sem esperar os 6 dias que faltam. Não dá para desfazer.');
    expect(purgeConsequence(item({ expiresAtMs: NOW + DAY_MS }), NOW)).toBe('Sai do D: agora, sem esperar o 1 dia que falta. Não dá para desfazer.');
    expect(purgeConsequence(item({ state: 'held' }), NOW)).toBe('Sai do D: agora. Não dá para desfazer.');
  });

  it('AC-35 after a restore the toast reports what came back and the conflicts left in the quarantine', () => {
    const report: RestoreReport = { path: 'x', restoredFiles: 2, restoredBytes: 10, conflicts: [], failures: [], isComplete: true };
    expect(restoreMessage(report)).toEqual({ message: 'Restaurado para o caminho original.', tone: 'info' });
    expect(restoreMessage({ ...report, isComplete: false, conflicts: [String.raw`C:\a.txt`] })).toEqual({
      message: '2 arquivos voltaram para o lugar; 1 conflito ficou na quarentena porque já existe algo no caminho original.',
      tone: 'alert',
    });
  });

  it("AC-06 the Painel widget shows the count, the size and when the next item expires", () => {
    expect(quarantineSummary(null, NOW)).toEqual({ count: 0, bytes: 0, nextText: 'Vazia.' });
    const summary = quarantineSummary(view([item({ sizeBytes: 3 * GB }), item({ id: 'b1-1', sizeBytes: GB, expiresAtMs: NOW + 2 * DAY_MS })]), NOW);
    expect(summary).toEqual({ count: 2, bytes: 4 * GB, nextText: 'O próximo expira em 2 dias.' });
    expect(quarantineSummary(view([item({ state: 'held' })]), NOW).nextText).toBe('Nenhum item expira: a limpeza falhou no meio.');
  });
});
