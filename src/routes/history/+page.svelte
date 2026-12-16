<script lang="ts">
  // Histórico (AC-33): cada lote com data, gatilho ("confirmada por você" ou "automático"), itens, pulados e
  // o espaço liberado; uma linha abre o detalhe por item com o resultado e a regra. Abaixo, cada
  // saída da quarentena: restaurado, apagado agora ou expirado na data fixada no lote (AC-36).
  // O lote da limpeza automática aparece marcado "automático" (desvio 5 do PRD); `?batch=<id>`,
  // do widget do Painel e da notificação, mostra só aquele lote, já aberto (AC-PG-55).
  import { page } from '$app/state';
  import { history, quarantine, quarantineLog } from '$lib/app-state';
  import { AUTO_TRIGGER_LABEL, isAutomatic } from '$lib/auto-clean';
  import { batchCounts, batchItemTitle, batchReadings, observedSpace, pendingCopy, itemStatusText, leftCount, TRIGGER_LABEL } from '$lib/batch';
  import { displayPath, formatBytes, formatDateTime } from '$lib/format';
  import { t } from '$lib/i18n.svelte';
  import { QUARANTINE_EVENT_LABEL, formatDate } from '$lib/quarantine';

  const filterId = $derived(page.url.searchParams.get('batch'));
  const batches = $derived(filterId ? $history.filter((batch) => batch.id === filterId) : $history);
  let pickedId = $state<string | null | undefined>(undefined);
  /** O lote filtrado abre sozinho; depois vale o que o dono clicar. */
  const openId = $derived(pickedId === undefined ? filterId : pickedId);

  function toggle(id: string) {
    pickedId = openId === id ? null : id;
  }

  const RESULT_CLASS: Record<string, string> = { done: 'ok', skipped: 'skip', failed: 'fail' };
</script>

<div class="page-head">
  <div>
    <h1>{t('history.heading')}</h1>
    {#if $history.length === 0}
      <p class="page-ctx">{t('history.context')}</p>
    {:else}
      <p class="page-ctx">{t('history.context_audit')}</p>
      <p>{t('history.intro')}</p>
    {/if}
  </div>
</div>

{#if $history.length === 0 && $quarantineLog.length === 0}
  <section class="panel empty-state" data-state="empty" data-aioson-id="history-empty">
    <h2 class="voice-human">{t('dashboard.last_cleanup.empty')}</h2>
    <p>{t('history.empty')}</p>
  </section>
{:else}
  {#if filterId}
    <div class="history-filter" data-aioson-id="history-filter">
      <span class="mono muted">{t(batches.length > 0 ? 'history.filter.one' : 'history.filter.missing')}</span>
      <a class="btn ghost sm" href="/history" onclick={() => (pickedId = undefined)}>{t('history.filter.all')}</a>
    </div>
  {/if}
  <div class="tbl-wrap" data-state="ready">
    <table class="tbl" aria-label={t('history.table_aria')} data-aioson-id="history-table">
      <thead>
        <tr>
          <th>{t('history.col.when')}</th>
          <th>{t('history.col.trigger')}</th>
          <th class="hide-sm-col">{t('history.col.items')}</th>
          <th class="hide-sm-col">{t('history.col.skipped')}</th>
          <th style="text-align: right">{t('history.col.freed')}</th>
        </tr>
      </thead>
      <tbody>
        {#each batches as batch (batch.id)}
          {@const counts = batchCounts(batch)}
          {@const isOpen = openId === batch.id}
          <!-- O clique na linha é atalho; o botão da data dá o mesmo acesso pelo teclado. -->
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <tr class="clickable" data-aioson-id="hist-{batch.id}" onclick={() => toggle(batch.id)}>
            <td class="mono">
              <button
                class="row-toggle"
                type="button"
                aria-expanded={isOpen}
                title={t('history.row_toggle')}
                onclick={(event) => {
                  event.stopPropagation();
                  toggle(batch.id);
                }}
                ><span class="chev" class:open={isOpen}><svg class="i" aria-hidden="true"><use href="#i-chev" /></svg></span
                >{formatDateTime(batch.finishedAtMs ?? batch.confirmedAtMs)}</button
              >
            </td>
            <td data-aioson-id="hist-trigger-{batch.id}">
              {#if isAutomatic(batch)}<span class="chip auto-chip">{t('history.automatic')}</span>{/if}
              {isAutomatic(batch) ? AUTO_TRIGGER_LABEL[batch.trigger] : TRIGGER_LABEL[batch.trigger]}{batch.status === 'cancelled'
                ? ` · ${t('history.cancelled')}`
                : batch.status === 'interrupted'
                  ? ` · ${t('batch.outcome.interrupted')}`
                  : ''}
            </td>
            <td class="hide-sm-col"
              >{t('history.items_cell', { total: counts.total, count: counts.deleted, quarantined: counts.quarantined })}</td
            >
            <td class="hide-sm-col">{leftCount(counts)}</td>
            <td class="r">{observedSpace(batch)}</td>
          </tr>
          {#if isOpen}
            <tr>
              <td colspan="5" style="background: var(--tinta-2)">
                <p class="muted" data-aioson-id="hist-readings">{batchReadings(batch)}</p>
                {#if batch.recovery}<p>{batch.recovery}</p>{/if}
                <ul class="exec-list" aria-label={t('batch.items_aria')} data-aioson-id="hist-items-{batch.id}">
                  {#each batch.items as item, index (item.candidateId)}
                    {@const copy = pendingCopy(batch, index, $quarantine?.items ?? [])}
                    <li class="exec-item hist-item" data-status={item.status} data-path={item.path}>
                      <div>
                        <div class="p">{batchItemTitle(item)}</div>
                        {#if item.status === 'done' && item.reason}<div class="muted">{item.reason}</div>{/if}
                        {#if copy}
                          <a class="btn ghost sm" href="/quarantine?copy={encodeURIComponent(copy.id)}" data-aioson-id="copy-{copy.id}">
                            {t(copy.isAvailable ? 'history.copy' : 'history.copy_unavailable')}
                          </a>
                        {/if}
                      </div>
                      <span class="st {RESULT_CLASS[item.status] ?? ''}">{itemStatusText(item)} · {item.rule}</span>
                      <span class="size">{t('batch.result.estimate', { size: formatBytes(item.estimatedBytes) })}</span>
                    </li>
                  {/each}
                </ul>
              </td>
            </tr>
          {/if}
        {/each}
      </tbody>
    </table>
  </div>
  {#if $quarantineLog.length > 0}
    <div class="panel-head" style="margin-top: 24px"><h2>{t('history.quarantine_log.heading')}</h2></div>
    <div class="tbl-wrap">
      <table class="tbl" aria-label={t('history.quarantine_log.heading')} data-aioson-id="quarantine-log">
        <thead>
          <tr>
            <th>{t('history.col.when')}</th>
            <th>{t('history.quarantine_log.col_what')}</th>
            <th>{t('quarantine.col.path')}</th>
            <th class="hide-sm-col">{t('quarantine.col.rule')}</th>
            <th style="text-align: right">{t('quarantine.col.size')}</th>
          </tr>
        </thead>
        <tbody>
          {#each $quarantineLog as event (`${event.recordId}-${event.atMs}-${event.kind}`)}
            <tr data-kind={event.kind}>
              <td class="mono">{formatDateTime(event.atMs)}</td>
              <td
                >{QUARANTINE_EVENT_LABEL[event.kind]}{event.kind === 'expired'
                  ? ` · ${t('history.quarantine_log.expired_on', { date: formatDate(event.expiresAtMs) })}`
                  : event.conflicts > 0
                    ? ` · ${t('history.quarantine_log.conflicts', { count: event.conflicts })}`
                    : ''}</td
              >
              <td class="p">{displayPath(event.path)}</td>
              <td class="hide-sm-col"><span class="rule-id">{event.rule}</span></td>
              <td class="r">{formatBytes(event.sizeBytes)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
{/if}

<style>
  .row-toggle {
    all: unset;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
  }
  .row-toggle:focus-visible {
    outline: 2px solid var(--zinco);
    outline-offset: 2px;
  }
  .hist-item {
    grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr) auto;
    overflow-wrap: anywhere;
  }
  .history-filter {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    margin-bottom: var(--s-3);
  }
  .auto-chip {
    margin-right: var(--s-2);
  }
</style>
