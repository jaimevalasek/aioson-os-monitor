<script lang="ts">
  // Execução do lote (CAP-execution): progresso por item com a conferência de cada um, "Cancelar"
  // que termina o item atual (AC-31), o resultado com o espaço liberado medido no C: (AC-25), os
  // pulados e falhos com o motivo (AC-26, AC-30) e o lote interrompido ao reabrir (AC-32).
  import { cancelBatch } from '$lib/api';
  import { batchView, diskStatus } from '$lib/app-state';
  import {
    batchCounts,
    batchItemTitle,
    batchOutcomeLabel,
    itemSizeText,
    itemStatusText,
    itemStepIndex,
    itemSteps,
    leftCount,
    plural,
  } from '$lib/batch';
  import { STATE_CHIP, STATE_LABEL, formatBytes, formatClock, formatDateTime } from '$lib/format';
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
      <h1>Nenhuma limpeza em andamento</h1>
      <p class="page-ctx">limpeza</p>
      <p>Marque itens na revisão e confirme para começar.</p>
    </div>
  </div>
  <section class="panel empty-state" data-state="empty" data-aioson-id="batch-empty">
    <h2 class="voice-human">Nada rodando.</h2>
    <a class="btn zinco" href="/review">Ir para a revisão</a>
  </section>
{:else if counts}
  <div class="page-head">
    <div>
      <h1>{isRunning ? 'Limpando o C:' : view.status === 'interrupted' ? 'Limpeza interrompida' : 'Limpeza concluída'}</h1>
      <p class="page-ctx">{isRunning ? 'lote confirmado por você' : 'resultado do lote'}</p>
    </div>
  </div>

  {#if view.interruptedAtMs}
    <div class="banner ok" style="margin-bottom: 16px" data-aioson-id="batch-recovered">
      <svg class="i lg" aria-hidden="true"><use href="#i-info" /></svg>
      <div class="b-body">
        <b>A limpeza anterior foi interrompida às {formatClock(view.interruptedAtMs)}</b>
        <p>
          {view.recovery ?? 'O app fechou no meio do lote.'} Os itens que não tinham começado ficaram no lugar e só rodam num novo lote
          confirmado.
        </p>
      </div>
    </div>
  {/if}

  {#if isRunning}
    <section class="panel" data-state="loading" aria-busy="true" data-aioson-id="batch-running">
      <div class="panel-head">
        <h2>Limpando {plural(counts.total, 'item', 'itens')}</h2>
        <span class="mono">{counts.processed} de {counts.total}</span>
      </div>
      <div
        class="progress"
        role="progressbar"
        aria-valuemin="0"
        aria-valuemax={counts.total}
        aria-valuenow={counts.processed}
        aria-label="Itens processados"
      >
        <span style:width="{(counts.processed / Math.max(1, counts.total)) * 100}%"></span>
      </div>
      <div class="batch-actions">
        <span class="muted" style="font-size: 13px">Cada item é conferido de novo antes de sair. Cancelar para depois do item atual.</span>
        {#if !view.interruptedAtMs}
          <button class="btn danger sm" type="button" disabled={view.cancelRequested} data-aioson-id="action-cancel-batch" onclick={cancel}
            ><svg class="i" aria-hidden="true"><use href="#i-stop" /></svg>{view.cancelRequested ? 'Cancelando após este item' : 'Cancelar'}</button
          >
        {/if}
      </div>
    </section>
  {:else}
    <section class="panel" data-state="success" data-aioson-id="batch-result">
      <span class="eyebrow">{batchOutcomeLabel(view)} · {formatDateTime(view.finishedAtMs ?? view.confirmedAtMs)}</span>
      <div class="result-head" style="margin-top: 12px">
        <div>
          <div class="big" data-aioson-id="batch-freed">{formatBytes(view.freedBytes)}</div>
          <span class="mono muted">liberados no C:</span>
        </div>
        {#if view.quarantinedBytes > 0}
          <div>
            <div class="mini-stat" data-aioson-id="batch-quarantined">
              <b>{formatBytes(view.quarantinedBytes)}</b><span class="mono muted">enviados à quarentena</span>
            </div>
          </div>
        {/if}
        {#if $diskStatus}
          <div>
            <div class="mini-stat"><b>{formatBytes($diskStatus.freeBytes)}</b><span class="mono muted">livres agora</span></div>
          </div>
          <span class="chip {STATE_CHIP[$diskStatus.state]}"><span class="dot"></span>{STATE_LABEL[$diskStatus.state]}</span>
        {/if}
      </div>
      {#if leftCount(counts) > 0}
        <div class="banner warn" style="margin-top: 16px" role="alert" data-state="error" data-aioson-id="batch-partial">
          <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
          <div class="b-body">
            <b
              >{[
                counts.skipped ? plural(counts.skipped, 'pulado', 'pulados') : '',
                counts.failed ? plural(counts.failed, 'com falha', 'com falha') : '',
                counts.notProcessed ? plural(counts.notProcessed, 'não processado', 'não processados') : '',
              ]
                .filter(Boolean)
                .join(' · ')}</b
            >
            <p>Itens pulados, com falha ou não processados continuam no lugar e voltam na próxima varredura.</p>
          </div>
        </div>
      {/if}
      <div style="display: flex; gap: 8px; margin-top: 16px; flex-wrap: wrap">
        <a class="btn zinco" href="/">Voltar ao painel</a>
        {#if counts.quarantined > 0}<a class="btn ghost" href="/quarantine">Ver a quarentena</a>{/if}
        <a class="btn ghost" href="/history">Ver no histórico</a>
      </div>
    </section>
  {/if}

  <div class="divider-pauta"></div>
  <section class="list">
    <ul class="exec-list" aria-label="Itens do lote" data-aioson-id="batch-items">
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
</style>
