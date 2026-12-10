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
  import { switchOffAway } from '$lib/away';
  import { formatClock } from '$lib/format';
  import { t } from '$lib/i18n.svelte';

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
    if ($scanSnapshot?.status === 'scanning') return t('tray_popover.scanning');
    if (totals) return t('tray_popover.list_ready', { size: formatBytes(totals.bytes), count: totals.count });
    return t(status?.state === 'healthy' ? 'tray_popover.nothing_to_do' : 'tray_popover.no_analysis');
  });
</script>

<div class="popover tray-popover" role="dialog" aria-label={t('tray_popover.aria')} data-aioson-id="tray-popover">
  <div style="display: flex; justify-content: space-between; align-items: center">
    <span class="eyebrow">Aioson OS Monitor · C:</span>
    {#if status}
      <span class="chip {STATE_CHIP[status.state]}" data-disk-state={status.state}><span class="dot"></span>{STATE_LABEL[status.state]}</span>
    {/if}
  </div>
  {#if status}
    <div><span class="pnum">{formatGbNumber(freeGb)}</span> <span class="mono muted">{t('settings.unit.gb_free')}</span></div>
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
        <span class="mono muted">{t('tray_popover.memory')}</span>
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
        <b>{sample.cpuPct === null ? '—' : `${formatPct(sample.cpuPct)}%`}{pressure.cpuState === 'saturated' ? ` · ${t('tray_popover.cpu_saturated')}` : ''}</b>
      </div>
    </div>
    {#if pressure.brakedCount > 0}
      <span class="soft" style="font-size: 13px">{t('tray_popover.braked', { count: pressure.brakedCount })}</span>
    {/if}
  {:else if pressure?.sampleError}
    <span class="soft" style="font-size: 13px">{t('tray_popover.sample_error')}</span>
  {/if}
  {#if away}
    <span class="chip gold" data-aioson-id="tray-away"
      ><svg class="i" aria-hidden="true"><use href="#i-moon" /></svg>{away.untilMs === null
        ? t('tray_popover.away_until_return')
        : t('tray_popover.away_until_clock', { clock: formatClock(away.untilMs) })}</span
    >
  {/if}
  <div class="p-actions">
    <button class="btn solid-zinco sm" type="button" onclick={() => openMainWindow('/')}>{t('tray_popover.open_dashboard')}</button>
    <button class="btn sm" type="button" onclick={() => openMainWindow('/health')}>{t('tray_popover.open_health')}</button>
    {#if away}
      <button class="btn sm" type="button" data-aioson-id="tray-away-off" disabled={isTurningOff} onclick={turnOff}>{t('tray_popover.away_off')}</button>
    {:else}
      <button class="btn sm" type="button" data-aioson-id="tray-away-open" onclick={() => openMainWindow('/health?away=open')}
        ><svg class="i" aria-hidden="true"><use href="#i-moon" /></svg>{t('away.leaving')}</button
      >
    {/if}
    <ScanNowButton size="sm" />
  </div>
</div>
