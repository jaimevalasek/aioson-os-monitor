<script lang="ts">
  // Popover da bandeja (AC-04, AC-PG-30): espaço livre, estado, memória e CPU, "Analisar agora",
  // "Abrir o painel" e "Abrir Saúde", e o modo ausente: "ausente até HH:MM" com "Desligar modo
  // ausente", ou "Estou saindo…", que abre o modal na janela principal (AC-PG-35, AC-PG-37).
  import ScanNowButton from '$lib/components/ScanNowButton.svelte';
  import { openMainWindow } from '$lib/api';
  import { MEMORY_STATE_INK, MEMORY_STATE_LABEL, formatPct, memorySourceText, pressureView } from '$lib/pressure';
  import { diskError, diskStatus, scanSnapshot, selectedIds } from '$lib/app-state';
  import { STATE_CHIP, STATE_LABEL, bytesToGb, formatBytes, formatGbNumber, rulerScaleMax } from '$lib/format';
  import { selectionTotals } from '$lib/review';
  import { awayUntilText, switchOffAway } from '$lib/away';

  const status = $derived($diskStatus);
  const freeGb = $derived(status ? bytesToGb(status.freeBytes) : 0);
  const scale = $derived(rulerScaleMax(freeGb, 0, status?.warningGb ?? 0));
  const pct = (value: number) => `${Math.min(100, (value / scale) * 100)}%`;
  const report = $derived($scanSnapshot?.report ?? null);
  const totals = $derived(report ? selectionTotals(report.candidates, $selectedIds) : null);
  const pressure = $derived($pressureView);
  const memoryState = $derived(pressure?.memoryState ?? 'normal');
  const away = $derived(pressure?.away?.on ? pressure.away : null);
  let isTurningOff = $state(false);

  async function turnOff() {
    isTurningOff = true;
    await switchOffAway();
    isTurningOff = false;
  }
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
  {#if pressure?.sample}
    {@const sample = pressure.sample}
    <div class="tray-row" data-aioson-id="tray-memory">
      <div class="tr-top">
        <span class="mono muted">memória</span>
        <b class={MEMORY_STATE_INK[memoryState]}>{formatPct(sample.memoryPct)}% · {MEMORY_STATE_LABEL[memoryState]}</b>
      </div>
      <div class="mini-track" aria-hidden="true">
        <span
          style:width="{Math.min(100, sample.memoryPct)}%"
          style:background={memoryState === 'normal' ? 'var(--patina)' : memoryState === 'attention' ? 'var(--cobre)' : 'var(--perigo)'}
        ></span>
      </div>
      <span class="mono muted" style="font-size: 12px" data-aioson-id="tray-memory-source">{memorySourceText(sample)}</span>
    </div>
    <div class="tray-row" data-aioson-id="tray-cpu">
      <div class="tr-top">
        <span class="mono muted">cpu</span>
        <b>{sample.cpuPct === null ? '—' : `${formatPct(sample.cpuPct)}%`}{pressure.cpuState === 'saturated' ? ' · saturada' : ''}</b>
      </div>
    </div>
    {#if pressure.brakedCount > 0}
      <span class="soft" style="font-size: 13px">{pressure.brakedCount === 1 ? '1 trabalho freado' : `${pressure.brakedCount} trabalhos freados`}</span>
    {/if}
  {:else if pressure?.sampleError}
    <span class="soft" style="font-size: 13px">Não deu para ler a memória e a CPU.</span>
  {/if}
  {#if away}
    <span class="chip gold" data-aioson-id="tray-away"
      ><svg class="i" aria-hidden="true"><use href="#i-moon" /></svg>ausente {awayUntilText(away).replace('até você voltar', 'até sua volta')}</span
    >
  {/if}
  <div class="p-actions">
    <button class="btn solid-zinco sm" type="button" onclick={() => openMainWindow('/')}>Abrir o painel</button>
    <button class="btn sm" type="button" onclick={() => openMainWindow('/health')}>Abrir Saúde</button>
    {#if away}
      <button class="btn sm" type="button" data-aioson-id="tray-away-off" disabled={isTurningOff} onclick={turnOff}>Desligar modo ausente</button>
    {:else}
      <button class="btn sm" type="button" data-aioson-id="tray-away-open" onclick={() => openMainWindow('/health?away=open')}
        ><svg class="i" aria-hidden="true"><use href="#i-moon" /></svg>Estou saindo…</button
      >
    {/if}
    <ScanNowButton size="sm" />
  </div>
</div>
