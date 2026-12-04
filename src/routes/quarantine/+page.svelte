<script lang="ts">
  // Quarentena (CAP-quarantine): itens incertos movidos ao destino, com caminho original, tamanho,
  // data de entrada e a expiração fixada na confirmação do lote (AC-34); "Restaurar" e "Apagar
  // agora" passam pelo modal (AC-35, AC-36, AC-56); com o destino inacessível, restaurar e expirar
  // ficam pausados (AC-37); com um lote em execução, as ações ficam desabilitadas com o motivo (RULE-15).
  import { onMount } from 'svelte';
  import { purgeQuarantineItem, restoreQuarantineItem, type QuarantineItem } from '$lib/api';
  import { applyQuarantine, isBatchActive, now, quarantine, refreshQuarantine } from '$lib/app-state';
  import ConfirmModal from '$lib/components/ConfirmModal.svelte';
  import { displayPath, formatBytes } from '$lib/format';
  import {
    driveLabel,
    expiryText,
    expiryTone,
    formatDate,
    purgeConsequence,
    purgeTitle,
    restoreConsequence,
    restoreMessage,
    restoreTitle,
  } from '$lib/quarantine';
  import { showToast } from '$lib/toasts';

  const BATCH_RUNNING = 'Uma limpeza está em andamento. Restaurar e apagar voltam quando ela terminar.';

  onMount(refreshQuarantine);

  const view = $derived($quarantine);
  const items = $derived(view?.items ?? []);
  const totalBytes = $derived(items.reduce((total, item) => total + item.sizeBytes, 0));
  const drive = $derived(view ? driveLabel(view.dir) : 'D:');
  const blocked = $derived(view?.blocked ?? ($isBatchActive ? BATCH_RUNNING : null));

  let pending = $state<{ kind: 'restore' | 'purge'; item: QuarantineItem } | null>(null);
  let isBusy = $state(false);

  function isLocked(item: QuarantineItem): boolean {
    return !item.isAvailable || blocked !== null || isBusy;
  }

  async function runConfirmed() {
    if (!pending || isBusy) return;
    const { kind, item } = pending;
    isBusy = true;
    try {
      if (kind === 'restore') {
        const result = await restoreQuarantineItem(item.id);
        applyQuarantine(result.quarantine);
        const { message, tone } = restoreMessage(result.report);
        showToast(message, { tone });
      } else {
        applyQuarantine(await purgeQuarantineItem(item.id));
        showToast('Apagado da quarentena.');
      }
    } catch (error) {
      showToast(String(error), { tone: 'alert' });
      refreshQuarantine();
    } finally {
      isBusy = false;
      pending = null;
    }
  }
</script>

<div class="page-head">
  <div>
    <h1>Quarentena</h1>
    <p class="page-ctx">{view?.dir ?? ''}</p>
    <p>
      O que é incerto não é apagado de vez: fica no {drive} por {view?.retentionDays ?? 7} dias e pode voltar para o lugar original. Ao
      expirar, sai do {drive} de vez: essa saída foi autorizada quando você confirmou o lote.
    </p>
  </div>
  <span class="mono muted" data-aioson-id="quarantine-total">{items.length} {items.length === 1 ? 'item' : 'itens'} · {formatBytes(totalBytes)}</span>
</div>

{#if view?.unavailableDrive}
  <div class="banner err" role="alert" data-state="error" style="margin-bottom: 16px" data-aioson-id="d-unavailable">
    <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
    <div class="b-body">
      <b>O {view.unavailableDrive} não está acessível</b>
      <p>
        Restaurar e expirar ficam pausados até o {view.unavailableDrive} voltar. Nada é apagado enquanto isso, e novos itens incertos são
        pulados em vez de apagados.
      </p>
    </div>
    <button class="btn sm" type="button" data-aioson-id="action-retry-drive" onclick={refreshQuarantine}>Tentar de novo</button>
  </div>
{/if}

{#if blocked}
  <div class="banner warn" role="status" style="margin-bottom: 16px" data-aioson-id="quarantine-blocked">
    <svg class="i lg" aria-hidden="true"><use href="#i-info" /></svg>
    <div class="b-body"><b>Ações pausadas</b><p>{blocked}</p></div>
  </div>
{/if}

{#if !view}
  <section class="panel empty-state" data-state="loading" aria-busy="true">
    <span class="skel" style="width: 220px"></span>
    <span class="skel" style="width: 140px"></span>
  </section>
{:else if items.length === 0}
  <section class="panel empty-state" data-state="empty" data-aioson-id="quarantine-empty">
    <h2 class="voice-human">A quarentena está vazia.</h2>
    <p>Itens incertos que você confirmar numa limpeza ficam aqui por {view.retentionDays} dias antes de expirar.</p>
    <a class="btn ghost" href="/review">Ir para a revisão</a>
  </section>
{:else}
  <div class="tbl-wrap" data-state="ready">
    <table class="tbl" aria-label="Itens em quarentena" data-aioson-id="quarantine-table">
      <thead>
        <tr>
          <th>Caminho original</th>
          <th class="hide-sm-col">Regra</th>
          <th>Movido em</th>
          <th>Expira</th>
          <th style="text-align: right">Tamanho</th>
          <th style="text-align: right">Ações</th>
        </tr>
      </thead>
      <tbody>
        {#each items as item (item.id)}
          <tr data-aioson-id="quar-{item.id}" data-path={item.path} data-state={item.state}>
            <td class="p">
              {displayPath(item.path)}{#if item.label}&nbsp;<span class="muted">({item.label})</span>{/if}
              {#if item.root !== view.dir}<div class="muted q-note">em {item.root}</div>{/if}
              {#if item.state === 'held' && item.note}<div class="q-note q-held">{item.note}</div>{/if}
              {#if item.conflicts.length > 0}
                <div class="q-note" data-aioson-id="conflicts-{item.id}">
                  {item.conflicts.length === 1 ? 'Conflito' : `${item.conflicts.length} conflitos`} (já existe no caminho original, não foi sobrescrito):
                  <ul class="q-conflicts">
                    {#each item.conflicts as conflict (conflict)}<li>{displayPath(conflict)}</li>{/each}
                  </ul>
                </div>
              {/if}
            </td>
            <td class="hide-sm-col"><span class="rule-id">{item.rule}</span></td>
            <td class="mono">{formatDate(item.movedAtMs)}</td>
            <td>
              <span class="chip {expiryTone(item, $now)}" data-aioson-id="expiry-{item.id}">{expiryText(item, $now)}</span>
              {#if item.state === 'active'}<div class="mono muted q-note">{formatDate(item.expiresAtMs)}</div>{/if}
            </td>
            <td class="r">{formatBytes(item.sizeBytes)}</td>
            <td>
              <div class="act">
                <button
                  class="btn zinco sm"
                  type="button"
                  disabled={isLocked(item)}
                  data-aioson-id="restore-{item.id}"
                  onclick={() => (pending = { kind: 'restore', item })}
                  ><svg class="i" aria-hidden="true"><use href="#i-undo" /></svg>Restaurar</button
                >
                <button
                  class="btn danger sm"
                  type="button"
                  disabled={isLocked(item)}
                  data-aioson-id="purge-{item.id}"
                  onclick={() => (pending = { kind: 'purge', item })}
                  ><svg class="i" aria-hidden="true"><use href="#i-trash" /></svg>Apagar agora</button
                >
              </div>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}

{#if pending?.kind === 'restore'}
  <ConfirmModal
    title={restoreTitle(pending.item)}
    consequence={restoreConsequence(pending.item)}
    confirmLabel="Restaurar {formatBytes(pending.item.sizeBytes)}"
    tone="solid-zinco"
    dataId="restore-modal"
    {isBusy}
    onConfirm={runConfirmed}
    onCancel={() => (pending = isBusy ? pending : null)}
  />
{:else if pending?.kind === 'purge'}
  <ConfirmModal
    title={purgeTitle(pending.item)}
    consequence={purgeConsequence(pending.item, $now)}
    confirmLabel="Apagar {formatBytes(pending.item.sizeBytes)}"
    tone="solid-danger"
    dataId="purge-modal"
    {isBusy}
    onConfirm={runConfirmed}
    onCancel={() => (pending = isBusy ? pending : null)}
  />
{/if}

<style>
  .q-note {
    margin-top: 4px;
    font: 400 var(--t-12) / 1.4 var(--f-sans);
    word-break: normal;
  }
  .q-held {
    color: var(--perigo-ink);
  }
  .q-conflicts {
    margin: 4px 0 0;
    padding-left: 16px;
    font-family: var(--f-mono);
    word-break: break-all;
  }
</style>
