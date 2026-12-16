import { get, writable } from 'svelte/store';
import { checkComparison, type Candidate } from './api';
import { isBatchActive, isConfirmOpen, isSelectionTouched, reviewRevision, reviewSelection, scanSnapshot, selectedIds } from './app-state';
import type { ChatTurn } from './monitor-chat';
import { isSelectable, selectionTotals } from './review';
import { t } from './i18n.svelte';

export function compareSelection(items: Candidate[], turn: ChatTurn, previous?: ChatTurn) {
  const { total, covered, findings } = turn.result;
  const byId = new Map(findings.map(f => [f.id, f]));
  if (!total || total !== items.length || covered !== total || findings.length !== total ||
      byId.size !== total || items.some(item => !byId.has(item.id) || !isSelectable(item))) return null;
  const rows = items.map(item => ({item, finding: byId.get(item.id)!}));
  // Unselected IDs never cross the consultation boundary. They need a manual mark and a new question.
  const removals = rows.filter(row => row.finding.destination === 'keep');
  const retained = rows.filter(row => row.finding.destination !== 'keep');
  const added = (id: string) => previous && previous.stamp === turn.stamp && !Object.hasOwn(previous.names, id);
  const additions = retained.filter(row => added(row.item.id));
  const kept = retained.filter(row => !added(row.item.id));
  return { removals, additions, kept };
}

export function previewSelection(items: Candidate[], removals: string[]) {
  const selected = new Set(items.map(item => item.id));
  for (const id of removals) selected.delete(id);
  return selectionTotals(items, selected);
}

interface Change {
  requestId: number;
  revision: number;
  stamp: number;
  removed: string[];
}
export const lastChange = writable<Change | null>(null);
export function resetUndo() {
  lastChange.set(null);
}

async function validate(change: Change, undo: boolean, cancelled: () => boolean) {
  const { requestId, revision, stamp } = change;
  const version = get(reviewRevision);
  const allowed = await checkComparison(requestId, revision, stamp, undo);
  if (cancelled() || version !== get(reviewRevision) || stamp !== get(scanSnapshot)?.report?.startedAtMs ||
      get(isConfirmOpen) || get(isBatchActive)) throw Error(t('comparison.changed'));
  return new Set(allowed);
}

export async function applyMarks(turn: ChatTurn, removed: string[], cancelled: () => boolean) {
  const report = get(scanSnapshot)?.report;
  const comparison = compareSelection(get(reviewSelection).items, turn);
  if (!report || turn.stamp !== report.startedAtMs || turn.reviewVersion !== get(reviewRevision) || !comparison || !removed.length ||
      removed.some(id => !comparison.removals.some(row => row.item.id === id))) throw Error(t('comparison.changed'));
  const change = {requestId: turn.requestId, revision:turn.revision, stamp:report.startedAtMs, removed};
  const allowed = await validate(change, false, cancelled);
  if (removed.some(id => !allowed.has(id))) throw Error(t('comparison.changed'));
  const next = new Set(get(selectedIds));
  for (const id of removed) next.delete(id);
  lastChange.set(change);
  isSelectionTouched.set(true);
  selectedIds.set(next);
}

export async function undoMarks(change: Change, cancelled: () => boolean) {
  const allowed = await validate(change, true, cancelled);
  const visible = new Set(get(reviewSelection).list.filter(item =>
    isSelectable(item) && !item.isActive && item.review?.applied !== 'keep').map(c => c.id));
  const next = new Set(get(selectedIds));
  let skipped = 0;
  for (const id of change.removed) {
    if (visible.has(id) && allowed.has(id)) next.add(id);
    else skipped++;
  }
  resetUndo();
  if (next.size !== get(selectedIds).size) selectedIds.set(next);
  return skipped;
}
