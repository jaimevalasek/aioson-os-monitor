<script lang="ts">
  // Execução do lote (CAP-execution): progresso por item com a conferência de cada um, "Cancelar"
  // que termina o item atual (AC-31), o resultado com o espaço liberado medido no C: (AC-25), os
  // pulados e falhos com o motivo (AC-26, AC-30) e o lote interrompido ao reabrir (AC-32).
  import { cancelBatch } from '$lib/api';
  import { batchView, diskStatus } from '$lib/app-state';
  import {
    batchCounts,
    batchReadings,
    observedSpace,
    batchItemTitle,
    batchOutcomeLabel,
    itemSizeText,
    itemStatusText,
    itemStepIndex,
    itemSteps,
    leftCount,
  } from '$lib/batch';
  import { STATE_CHIP, STATE_LABEL, formatBytes, formatClock, formatDateTime } from '$lib/format';
  import { t } from '$lib/i18n.svelte';
  import { showToast } from '$lib/toasts';

  const view = $derived($batchView);
  const isRunning = $derived(view?.status === 'running');
  const counts = $derived(view ? batchCounts(view) : null);

  const STATUS_CLASS: Record<string, string> = { done: 'ok', skipped: 'skip', running: 'run', failed: 'fail' };
  const STATUS_ICON: Record<string, string> = {
    waiting: 'i-dots',
    running: 'i-play',
    done: 'i-check',
    skipped: 'i-alert',
    failed: 'i-alert',
    notProcessed: 'i-stop',
  };

  async function cancel() {
    try {
      batchView.set(await cancelBatch());
    } catch (error) {
      showToast(String(error), { tone: 'alert' });
    }
  }
</script>

{#if !view}
  <div class="page-head">
    <div>
      <h1>{t('batch.empty.heading')}</h1>
      <p class="page-ctx">{t('batch.empty.context')}</p>
      <p>{t('batch.empty.intro')}</p>
    </div>
  </div>
  <section class="panel empty-state" data-state="empty" data-aioson-id="batch-empty">
    <h2 class="voice-human">{t('batch.empty.nothing')}</h2>
    <a class="btn zinco" href="/review">{t('batch.empty.open_review')}</a>
  </section>
{:else if counts}
  <div class="page-head">
    <div>
      <h1>{t(isRunning ? 'batch.heading.running' : view.status === 'interrupted' ? 'batch.heading.interrupted' : 'batch.heading.done')}</h1>
      <p class="page-ctx">{t(isRunning ? 'batch.context.running' : 'batch.context.done')}</p>
    </div>
  </div>

  {#if view.interruptedAtMs}
    <div class="banner ok" style="margin-bottom: 16px" data-aioson-id="batch-recovered">
      <svg class="i lg" aria-hidden="true"><use href="#i-info" /></svg>
      <div class="b-body">
        <b>{t('batch.recovered.title', { time: formatClock(view.interruptedAtMs) })}</b>
        <p>{view.recovery ?? t('batch.recovered.default')} {t('batch.recovered.text')}</p>
      </div>
    </div>
  {/if}

  {#if isRunning}
    <section class="panel" data-state="loading" aria-busy="true" data-aioson-id="batch-running">
      <div class="panel-head">
        <h2>{t('batch.running.heading', { items: t('common.items', { count: counts.total }) })}</h2>
        <span class="mono">{t('batch.running.progress', { done: counts.processed, total: counts.total })}</span>
      </div>
      <div
        class="progress"
        role="progressbar"
        aria-valuemin="0"
        aria-valuemax={counts.total}
        aria-valuenow={counts.processed}
        aria-label={t('batch.running.aria')}
      >
        <span style:width="{(counts.processed / Math.max(1, counts.total)) * 100}%"></span>
      </div>
      <div class="batch-actions">
        <span class="muted" style="font-size: 13px">{t('batch.running.note')}</span>
        {#if !view.interruptedAtMs}
          <button class="btn danger sm" type="button" disabled={view.cancelRequested} data-aioson-id="action-cancel-batch" onclick={cancel}
            ><svg class="i" aria-hidden="true"><use href="#i-stop" /></svg>{t(
              view.cancelRequested ? 'batch.running.cancelling' : 'confirm.cancel',
            )}</button
          >
        {/if}
      </div>
    </section>
  {:else}
    <section class="panel" data-state="success" data-aioson-id="batch-result">
      <span class="eyebrow">{batchOutcomeLabel(view)} · {formatDateTime(view.finishedAtMs ?? view.confirmedAtMs)}</span>
      <div class="result-head" style="margin-top: 12px">
        <div>
          <div class="big" class:decrease={view.freeAfterBytes != null && view.freeBeforeBytes != null && view.freeAfterBytes < view.freeBeforeBytes}
            class:unknown={view.freeAfterBytes == null || view.freeBeforeBytes == null} data-aioson-id="batch-freed">{observedSpace(view)}</div>
          <span class="mono muted">{t('batch.result.freed')}</span>
        </div>
        {#if view.quarantinedBytes > 0}
          <div>
            <div class="mini-stat" data-aioson-id="batch-quarantined">
              <b>{formatBytes(view.quarantinedBytes)}</b><span class="mono muted">{t('batch.result.quarantined')}</span>
            </div>
          </div>
        {/if}
        {#if $diskStatus}
          <div>
            <div class="mini-stat"><b>{formatBytes($diskStatus.freeBytes)}</b><span class="mono muted">{t('batch.result.free_now')}</span></div>
          </div>
          <span class="chip {STATE_CHIP[$diskStatus.state]}"><span class="dot"></span>{STATE_LABEL[$diskStatus.state]}</span>
        {/if}
      </div>
      <p class="muted" data-aioson-id="batch-readings">{batchReadings(view)}</p>
      {#if leftCount(counts) > 0}
        <div class="banner warn" style="margin-top: 16px" role="alert" data-state="error" data-aioson-id="batch-partial">
          <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
          <div class="b-body">
            <b
              >{[
                counts.skipped ? t('dashboard.last_cleanup.skipped', { count: counts.skipped }) : '',
                counts.failed ? t('batch.result.failed', { count: counts.failed }) : '',
                counts.notProcessed ? t('batch.result.not_processed', { count: counts.notProcessed }) : '',
              ]
                .filter(Boolean)
                .join(' · ')}</b
            >
            <p>{t('batch.result.partial_note')}</p>
          </div>
        </div>
      {/if}
      <div style="display: flex; gap: 8px; margin-top: 16px; flex-wrap: wrap">
        <a class="btn zinco" href="/">{t('batch.result.back')}</a>
        {#if counts.quarantined > 0}<a class="btn ghost" href="/quarantine">{t('dashboard.quarantine.open')}</a>{/if}
        <a class="btn ghost" href="/history">{t('batch.result.open_history')}</a>
      </div>
    </section>
  {/if}

  <div class="divider-pauta"></div>
  <section class="list">
    <ul class="exec-list" aria-label={t('batch.items_aria')} data-aioson-id="batch-items">
      {#each view.items as item (item.candidateId)}
        {@const steps = itemSteps(item)}
        {@const stepIndex = itemStepIndex(item)}
        <li class="exec-item" data-aioson-id="exec-{item.candidateId}" data-status={item.status} data-path={item.path}>
          <span class="st-icon {STATUS_CLASS[item.status] ?? ''}"
            ><svg class="i" aria-hidden="true"><use href="#{STATUS_ICON[item.status]}" /></svg></span
          >
          <div class="st-col" style="min-width: 0">
            <div class="p" title={item.path}>{batchItemTitle(item)}</div>
            {#if item.status === 'running' || item.status === 'done'}
              <div class="steps-mini">
                {#each steps as step, index (step)}
                  {#if index > 0}<span>›</span>{/if}
                  <span class:done={index < stepIndex} class:cur={index === stepIndex && item.status === 'running'}>{step}</span>
                {/each}
              </div>
            {/if}
            {#if item.status === 'done' && item.reason}<div class="steps-mini">{item.reason}</div>{/if}
          </div>
          <span class="st {STATUS_CLASS[item.status] ?? ''}">{itemStatusText(item)}</span>
          <span class="size">{itemSizeText(item)}</span>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .batch-actions {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-top: 12px;
    gap: 12px;
    flex-wrap: wrap;
  }
  .big.decrease { color: var(--cobre-ink); }
  .big.unknown { color: var(--fumaca); }
</style>
