<script lang="ts">
  // Histórico (AC-33): cada lote com data, gatilho ("confirmada por você" ou "automático"), itens, pulados e
  // o espaço liberado; uma linha abre o detalhe por item com o resultado e a regra. Abaixo, cada
  // saída da quarentena: restaurado, apagado agora ou expirado na data fixada no lote (AC-36).
  // O lote da limpeza automática aparece marcado "automático" (desvio 5 do PRD); `?batch=<id>`,
  // do widget do Painel e da notificação, mostra só aquele lote, já aberto (AC-PG-55).
  import { page } from '$app/state';
  import { history, quarantineLog } from '$lib/app-state';
  import { AUTO_TRIGGER_LABEL, isAutomatic } from '$lib/auto-clean';
  import { batchCounts, batchItemTitle, itemSizeText, itemStatusText, leftCount, TRIGGER_LABEL } from '$lib/batch';
  import { displayPath, formatBytes, formatDateTime } from '$lib/format';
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
    <h1>Limpezas anteriores</h1>
    {#if $history.length === 0}
      <p class="page-ctx">histórico</p>
    {:else}
      <p class="page-ctx">histórico · auditoria local</p>
      <p>Somente leitura. Cada linha guarda o que saiu, quando, quanto e por qual regra. Clique numa linha para ver os itens.</p>
    {/if}
  </div>
</div>

{#if $history.length === 0 && $quarantineLog.length === 0}
  <section class="panel empty-state" data-state="empty" data-aioson-id="history-empty">
    <h2 class="voice-human">Nenhuma limpeza ainda.</h2>
    <p>Cada lote que você confirmar, e cada limpeza automática do regenerável, aparece aqui, com o que saiu, o que foi pulado e por qual regra.</p>
  </section>
{:else}
  {#if filterId}
    <div class="history-filter" data-aioson-id="history-filter">
      <span class="mono muted">{batches.length > 0 ? 'um lote' : 'esse lote não está no histórico'}</span>
      <a class="btn ghost sm" href="/history" onclick={() => (pickedId = undefined)}>Ver todas as limpezas</a>
    </div>
  {/if}
  <div class="tbl-wrap" data-state="ready">
    <table class="tbl" aria-label="Lotes de limpeza" data-aioson-id="history-table">
      <thead>
        <tr>
          <th>Quando</th>
          <th>Gatilho</th>
          <th class="hide-sm-col">Itens</th>
          <th class="hide-sm-col">Pulados</th>
          <th style="text-align: right">Liberado</th>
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
                title="Ver os itens deste lote"
                onclick={(event) => {
                  event.stopPropagation();
                  toggle(batch.id);
                }}
                ><span class="chev" class:open={isOpen}><svg class="i" aria-hidden="true"><use href="#i-chev" /></svg></span
                >{formatDateTime(batch.finishedAtMs ?? batch.confirmedAtMs)}</button
              >
            </td>
            <td data-aioson-id="hist-trigger-{batch.id}">
              {#if isAutomatic(batch)}<span class="chip auto-chip">automático</span>{/if}
              {isAutomatic(batch) ? AUTO_TRIGGER_LABEL[batch.trigger] : TRIGGER_LABEL[batch.trigger]}{batch.status === 'cancelled'
                ? ' · cancelada'
                : batch.status === 'interrupted'
                  ? ' · interrompida'
                  : ''}
            </td>
            <td class="hide-sm-col">{counts.total} ({counts.deleted} apagados, {counts.quarantined} quarentena)</td>
            <td class="hide-sm-col">{leftCount(counts)}</td>
            <td class="r">{formatBytes(batch.freedBytes)}</td>
          </tr>
          {#if isOpen}
            <tr>
              <td colspan="5" style="background: var(--tinta-2)">
                <ul class="exec-list" aria-label="Itens do lote" data-aioson-id="hist-items-{batch.id}">
                  {#each batch.items as item (item.candidateId)}
                    <li class="exec-item hist-item" data-status={item.status} data-path={item.path}>
                      <div class="p">{batchItemTitle(item)}</div>
                      <span class="st {RESULT_CLASS[item.status] ?? ''}">{itemStatusText(item)} · {item.rule}</span>
                      <span class="size">{item.status === 'done' ? itemSizeText(item) : '0 MB'}</span>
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
    <div class="panel-head" style="margin-top: 24px"><h2>Saídas da quarentena</h2></div>
    <div class="tbl-wrap">
      <table class="tbl" aria-label="Saídas da quarentena" data-aioson-id="quarantine-log">
        <thead>
          <tr>
            <th>Quando</th>
            <th>O que aconteceu</th>
            <th>Caminho original</th>
            <th class="hide-sm-col">Regra</th>
            <th style="text-align: right">Tamanho</th>
          </tr>
        </thead>
        <tbody>
          {#each $quarantineLog as event (`${event.recordId}-${event.atMs}-${event.kind}`)}
            <tr data-kind={event.kind}>
              <td class="mono">{formatDateTime(event.atMs)}</td>
              <td
                >{QUARANTINE_EVENT_LABEL[event.kind]}{event.kind === 'expired'
                  ? ` · data fixada no lote (${formatDate(event.expiresAtMs)})`
                  : event.conflicts > 0
                    ? ` · ${event.conflicts} ${event.conflicts === 1 ? 'conflito ficou' : 'conflitos ficaram'}`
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
    grid-template-columns: minmax(0, 1fr) auto 84px;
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
