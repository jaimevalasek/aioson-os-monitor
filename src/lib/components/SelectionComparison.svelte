<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { diskStatus, isBatchActive, reviewRevision, reviewSelection, scanSnapshot } from '$lib/app-state';
  import { formatBytes } from '$lib/format';
  import { t } from '$lib/i18n.svelte';
  import type { ChatTurn } from '$lib/monitor-chat';
  import { candidateTitle, findRule } from '$lib/review';
  import { applyMarks, compareSelection, lastChange, previewSelection, undoMarks } from '$lib/selection-comparison';
  import ConfirmModal from './ConfirmModal.svelte';

  let {turn, previous, revision, blocked, onRetry}: {
    turn?: ChatTurn; previous?: ChatTurn; revision: number; blocked: boolean; onRetry: (question: string) => void;
  } = $props();
  let opened = $state<number | null>(null);
  let chosen = $state<string[]>([]);
  let message = $state('');
  let pending = $state(false);
  let undoButton = $state<HTMLButtonElement>();
  let status = $state<HTMLDivElement>();
  let disposed = false;
  onDestroy(() => {disposed = true;});
  const report = $derived($scanSnapshot?.report);
  const locked = $derived(blocked || $isBatchActive);
  const selection = $derived($reviewSelection);
  const diff = $derived(turn && turn.revision === revision && turn.reviewVersion === $reviewRevision
    ? compareSelection(selection.items, turn, previous) : null);
  const after = $derived(previewSelection(selection.items, chosen));
  const change = $derived($lastChange?.stamp === report?.startedAtMs ? $lastChange : null);
  const applied = $derived(change && change.requestId === turn?.requestId);

  function open() {
    if (!diff || !turn) return;
    chosen = diff.removals.map(row => row.item.id);
    opened = turn.requestId;
    message = '';
  }

  async function apply() {
    if (!turn || !diff || locked || pending || !chosen.length) return;
    const id = turn.requestId;
    pending = true;
    try {
      await applyMarks(turn, [...chosen], () => disposed || locked || opened !== id || turn?.requestId !== id);
      message = t('comparison.applied');
    } catch (error) {
      if (opened !== id) return;
      reviewRevision.update(version => version + 1);
      message = error instanceof Error ? error.message : String(error);
    } finally {
      opened = null;
      pending = false;
    }
    await tick();
    if (!locked) (undoButton ?? status)?.focus();
  }

  async function undo() {
    if (!change || locked || pending) return;
    pending = true;
    try {
      const skipped = await undoMarks(change, () => disposed || locked);
      message = skipped ? t('comparison.skipped',{count:skipped}) : t('comparison.restored');
    } catch (error) {
      message = error instanceof Error ? error.message : String(error);
    } finally {
      pending = false;
    }
    await tick();
    if (!locked) status?.focus();
  }
</script>

{#if turn?.result?.total}
  {#if diff}
    <button class="btn solid-zinco" data-aioson-id="compare-selection" disabled={locked || pending} onclick={open}>
      {t('comparison.title')}
    </button>
  {:else if !applied}
    <button class="btn sm" disabled={locked || pending} onclick={() => turn && onRetry(turn.question)}>
      {t('comparison.retry')}
    </button>
  {/if}
{/if}
{#if change}
  <button class="btn" disabled={locked || pending} bind:this={undoButton} onclick={undo}>{t('comparison.undo')}</button>
{/if}
<div role="status" tabindex="-1" bind:this={status} hidden={!message && !pending}>
  {pending ? t('comparison.checking') : message}
</div>

{#if opened !== null && opened === turn?.requestId && diff && report && (!locked || pending)}
  <ConfirmModal title={t('comparison.title')} consequence={t('comparison.onlyMarks')}
    confirmLabel={t('comparison.apply')} tone="solid-zinco" dataId="apply-marks"
    isBusy={pending} isConfirmDisabled={!chosen.length || locked}
    onConfirm={apply} onCancel={() => opened = null}>
    <div class="summary mono" aria-live="polite">
      <strong>{formatBytes(selection.totals.bytes)} → {formatBytes(after.bytes)}</strong>
      <span>{t('comparison.split',{direct:formatBytes(after.deleteBytes), held:formatBytes(after.quarantineBytes)})}</span>
      {#if $diskStatus}
        <span>{t('comparison.projection',{before:formatBytes($diskStatus.freeBytes + selection.totals.deleteBytes),
          after:formatBytes($diskStatus.freeBytes + after.deleteBytes)})}</span>
      {/if}
    </div>
    <div class="rows">
      <h3>{t('comparison.remove',{count:diff.removals.length})}</h3>
      {#each diff.removals as {item, finding} (item.id)}
        <label>
          <input type="checkbox" bind:group={chosen} value={item.id} disabled={pending}/>
          <span>
            <b class="mono">{candidateTitle(item)} · {formatBytes(item.sizeBytes)}</b>
            <span>{t('chat.reason.' + finding.reason)} {finding.why}</span>
            <small>{t('comparison.cost',{cost:item.review?.regenCost || findRule(report,item.rule)?.regenCost || t('chat.missing')})}</small>
          </span>
        </label>
      {/each}
      {#each [diff.additions, diff.kept] as group, index}
        {#if !index || group.length}
          <h3>{t(index ? 'comparison.keep' : 'comparison.add',{count:group.length})}</h3>
        {/if}
        {#if !index}<p>{t('comparison.outside')}</p>{/if}
        {#each group as {item, finding} (item.id)}
          <div class="item">
            <b class="mono">{candidateTitle(item)} · {formatBytes(item.sizeBytes)}</b>
            <span>{t('chat.reason.' + finding.reason)} {finding.why}</span>
            <small>{t('comparison.cost',{cost:item.review?.regenCost || findRule(report,item.rule)?.regenCost || t('chat.missing')})}</small>
          </div>
        {/each}
      {/each}
    </div>
  </ConfirmModal>
{/if}

<style>
  .summary, .item, label > span {display:grid; gap:var(--s-1); min-width:0}
  .summary {color:var(--zinco); font-size:var(--t-13)}
  .rows {max-height:40vh; overflow:auto; overflow-wrap:anywhere; line-height:1.45; font-size:var(--t-13)}
  h3 {font-size:var(--t-14); margin:var(--s-3) 0 var(--s-1)}
  p {margin:0}
  label,.item {border-top:1px solid var(--linha); padding:var(--s-2) 0}
  label {display:flex; align-items:start; gap:var(--s-2); cursor:pointer}
  input {accent-color:var(--zinco); flex:none; width:16px; height:16px}
  input:focus-visible {outline:2px solid var(--zinco); outline-offset:2px}
  small {color:var(--marfim-2);font-size:var(--t-12)}
</style>
