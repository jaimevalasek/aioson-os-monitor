<script lang="ts">
  // Corpo do modal do lote (AC-23): o que sai de vez ("Não dá para desfazer."), o que vai para a
  // quarentena com o destino, "Restaurável por N dias" e a data de saída fixada nesta confirmação,
  // a lista de cada item com a linha de comando dos itens por comando, os itens que a IA rebaixou
  // para a quarentena (AC-53) e o aviso quando o destino da quarentena não pode receber os incertos (AC-29).
  import type { BatchProposal } from '$lib/api';
  import { proposalLine } from '$lib/batch';
  import { formatBytes } from '$lib/format';
  import { t } from '$lib/i18n.svelte';
  import { driveLabel, formatDate } from '$lib/quarantine';

  interface Props {
    proposal: BatchProposal;
  }
  let { proposal }: Props = $props();

  const drive = $derived(driveLabel(proposal.quarantineDir));
  const note = $derived(proposal.quarantineNote ? proposal.quarantineNote[0].toUpperCase() + proposal.quarantineNote.slice(1) : '');
  const demotedCount = $derived(proposal.items.filter((item) => item.demotedByAi).length);
</script>

<p class="muted">{t('batch.summary.estimate', { size: formatBytes(proposal.deleteBytes) })}</p>
<div class="m-rows">
  {#if proposal.deleteCount > 0}
    <div class="m-row kill" data-aioson-id="summary-delete">
      <span
        ><svg class="i" aria-hidden="true"><use href="#i-trash" /></svg> {t('batch.summary.delete', { items: t('common.items', { count: proposal.deleteCount }) })}
        <b>{t('batch.summary.no_undo')}</b></span
      >
      <b class="mono">{formatBytes(proposal.deleteBytes)}</b>
    </div>
  {/if}
  {#if proposal.quarantineCount > 0}
    <div class="m-row quar" data-aioson-id="summary-quarantine">
      <span
        ><svg class="i" aria-hidden="true"><use href="#i-move" /></svg> {t('batch.summary.quarantine', {
          dir: proposal.quarantineDir,
          items: t('common.items', { count: proposal.quarantineCount }),
          days: t('batch.summary.days', { count: proposal.quarantineRetentionDays }),
          date: formatDate(proposal.quarantineExpiresAtMs),
          drive,
        })}</span
      >
      <b class="mono">{formatBytes(proposal.quarantineBytes)}</b>
    </div>
  {/if}
</div>
{#if demotedCount > 0}
  <p class="muted" style="margin: 8px 0 0" data-aioson-id="summary-ai-demoted">
    {t('batch.summary.demoted', { count: demotedCount })}
  </p>
{/if}
<ul class="m-list" aria-label={t('batch.items_aria')} data-aioson-id="summary-items">
  {#each proposal.items as item (item.candidateId)}
    <li data-action={item.action}>{#if item.action === 'command'}{item.path} · {/if}{proposalLine(item)}</li>
  {/each}
</ul>
{#if proposal.quarantineCount > 0 && proposal.quarantineNote}
  <div class="banner err" role="alert" data-state="error" style="margin-top: 12px" data-aioson-id="summary-quarantine-note">
    <svg class="i" aria-hidden="true"><use href="#i-alert" /></svg>
    <div class="b-body">
      <b>{t('batch.summary.quarantine_blocked')}</b>
      <p>{note}. {t('batch.summary.uncertain_skipped', { count: proposal.quarantineCount })}</p>
    </div>
  </div>
{/if}

<style>
  .m-list, .m-row > span { overflow-wrap: anywhere; }
  .m-row > b { white-space: nowrap; }
</style>
