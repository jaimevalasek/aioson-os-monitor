<script lang="ts">
  // Corpo do modal do lote (AC-23): o que sai de vez ("Não dá para desfazer."), o que vai para a
  // quarentena com o destino, "Restaurável por N dias" e a data de saída fixada nesta confirmação,
  // a lista de cada item com a linha de comando dos itens por comando, os itens que a IA rebaixou
  // para a quarentena (AC-53) e o aviso quando o destino da quarentena não pode receber os incertos (AC-29).
  import type { BatchProposal } from '$lib/api';
  import { plural, proposalLine } from '$lib/batch';
  import { formatBytes } from '$lib/format';
  import { driveLabel, formatDate } from '$lib/quarantine';

  interface Props {
    proposal: BatchProposal;
  }
  let { proposal }: Props = $props();

  const drive = $derived(driveLabel(proposal.quarantineDir));
  const note = $derived(proposal.quarantineNote ? proposal.quarantineNote[0].toUpperCase() + proposal.quarantineNote.slice(1) : '');
  const demotedCount = $derived(proposal.items.filter((item) => item.demotedByAi).length);
</script>

<div class="m-rows">
  {#if proposal.deleteCount > 0}
    <div class="m-row kill" data-aioson-id="summary-delete">
      <span
        ><svg class="i" aria-hidden="true"><use href="#i-trash" /></svg> Apagar de vez: {plural(proposal.deleteCount, 'item', 'itens')}.
        <b>Não dá para desfazer.</b></span
      >
      <b class="mono">{formatBytes(proposal.deleteBytes)}</b>
    </div>
  {/if}
  {#if proposal.quarantineCount > 0}
    <div class="m-row quar" data-aioson-id="summary-quarantine">
      <span
        ><svg class="i" aria-hidden="true"><use href="#i-move" /></svg> Mover para a quarentena em {proposal.quarantineDir}:
        {plural(proposal.quarantineCount, 'item', 'itens')}. Restaurável por {plural(proposal.quarantineRetentionDays, 'dia', 'dias')}, até
        {formatDate(proposal.quarantineExpiresAtMs)}; depois sai do {drive} de vez, sem novo pedido.</span
      >
      <b class="mono">{formatBytes(proposal.quarantineBytes)}</b>
    </div>
  {/if}
</div>
{#if demotedCount > 0}
  <p class="muted" style="margin: 8px 0 0" data-aioson-id="summary-ai-demoted">
    {plural(demotedCount, 'item rebaixado', 'itens rebaixados')} pela IA {demotedCount === 1 ? 'vai' : 'vão'} para a quarentena em vez de
    sair de vez.
  </p>
{/if}
<ul class="m-list" aria-label="Itens do lote" data-aioson-id="summary-items">
  {#each proposal.items as item (item.candidateId)}
    <li data-action={item.action}>{proposalLine(item)}</li>
  {/each}
</ul>
{#if proposal.quarantineCount > 0 && proposal.quarantineNote}
  <div class="banner err" role="alert" data-state="error" style="margin-top: 12px" data-aioson-id="summary-quarantine-note">
    <svg class="i" aria-hidden="true"><use href="#i-alert" /></svg>
    <div class="b-body">
      <b>A quarentena não pode receber os incertos agora</b>
      <p>{note}. {plural(proposal.quarantineCount, 'item incerto será pulado', 'itens incertos serão pulados')}, não apagados.</p>
    </div>
  </div>
{/if}
