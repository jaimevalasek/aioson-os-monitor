<script lang="ts">
  // Popover da bandeja (AC-04): espaço livre, estado, "Analisar agora" e "Abrir".
  import ScanNowButton from '$lib/components/ScanNowButton.svelte';
  import { openMainWindow } from '$lib/api';
  import { diskError, diskStatus, scanSnapshot, selectedIds } from '$lib/app-state';
  import { STATE_CHIP, STATE_LABEL, bytesToGb, formatBytes, formatGbNumber, rulerScaleMax } from '$lib/format';
  import { selectionTotals } from '$lib/review';

  const status = $derived($diskStatus);
  const freeGb = $derived(status ? bytesToGb(status.freeBytes) : 0);
  const scale = $derived(rulerScaleMax(freeGb, 0, status?.warningGb ?? 0));
  const pct = (value: number) => `${Math.min(100, (value / scale) * 100)}%`;
  const report = $derived($scanSnapshot?.report ?? null);
  const totals = $derived(report ? selectionTotals(report.candidates, $selectedIds) : null);
  const summary = $derived.by(() => {
    if ($scanSnapshot?.status === 'scanning') return 'Analisando o C:…';
    if (totals) return `Lista pronta: ${formatBytes(totals.bytes)} em ${totals.count} itens marcados.`;
    return status?.state === 'healthy' ? 'Nada pede ação.' : 'Nenhuma análise ainda.';
  });
</script>

<div class="popover tray-popover" role="dialog" aria-label="Aioson OS Monitor na bandeja" data-aioson-id="tray-popover">
  <div style="display: flex; justify-content: space-between; align-items: center">
    <span class="eyebrow">Aioson OS Monitor · C:</span>
    {#if status}
      <span class="chip {STATE_CHIP[status.state]}" data-disk-state={status.state}><span class="dot"></span>{STATE_LABEL[status.state]}</span>
    {/if}
  </div>
  {#if status}
    <div><span class="pnum">{formatGbNumber(freeGb)}</span> <span class="mono muted">GB livres</span></div>
    <div class="mini-track" aria-hidden="true">
      <span style:width={pct(freeGb)}></span>
      <i style:left={pct(status.warningGb)} style:background="var(--cobre)"></i>
      <i style:left={pct(status.criticalGb)} style:background="var(--perigo)"></i>
    </div>
    <span class="soft" style="font-size: 13px" data-aioson-id="tray-summary">{summary}</span>
  {:else if $diskError}
    <span class="soft" style="font-size: 13px">{$diskError}</span>
  {/if}
  <div class="p-actions">
    <button class="btn solid-zinco sm" type="button" onclick={() => openMainWindow('/')}>Abrir o painel</button>
    <ScanNowButton size="sm" />
  </div>
</div>
