<script lang="ts">
  // Widget "limpeza automática do regenerável" do Painel (AC-PG-55, desvio 8 do PRD): GB, hora e
  // itens do último lote automático, que leva ao Histórico filtrado nele, e "Configurar". Sem
  // nenhum, "Nenhuma limpeza automática ainda.".
  import type { BatchView } from '$lib/api';
  import { autoBatchLine, autoCleanWidgetNote, historyHref, lastAutoBatch } from '$lib/auto-clean';
  import { formatBytes } from '$lib/format';
  import { t } from '$lib/i18n.svelte';

  interface Props {
    /** O Histórico, do lote mais novo ao mais antigo. */
    batches: BatchView[];
    nowMs: number;
    isOn: boolean;
    warningGb: number | null;
    waiting: string | null;
  }

  let { batches, nowMs, isOn, warningGb, waiting }: Props = $props();
  const last = $derived(lastAutoBatch(batches));
  const note = $derived(autoCleanWidgetNote(isOn, warningGb, waiting));
</script>

<section class="panel span-5" data-aioson-id="widget-autoclean" data-state={last ? 'ready' : 'empty'}>
  <span class="eyebrow">{t('auto_clean.widget.eyebrow')}</span>
  {#if last}
    <a class="mini-stat widget-drill" style="margin-top: 12px" href={historyHref(last)} data-aioson-id="autoclean-last">
      <b>{formatBytes(last.freedBytes)}</b><span class="mono muted">{autoBatchLine(last, nowMs)}</span>
    </a>
  {:else}
    <div class="mini-stat" style="margin-top: 12px"><b>—</b><span class="mono muted">{t('dashboard.last_cleanup.none')}</span></div>
    <p class="soft" style="margin: 4px 0 0" data-aioson-id="autoclean-empty">{t('auto_clean.widget.empty')}</p>
  {/if}
  <p class="soft" style="margin: 8px 0 0; font-size: var(--t-13)" data-aioson-id="autoclean-note">{note}</p>
  <div class="autoclean-actions">
    {#if last}
      <a class="btn ghost sm" href={historyHref(last)}
        >{t('notify.auto_clean.action_history')}<svg class="i" aria-hidden="true"><use href="#i-arrow" /></svg></a
      >
    {/if}
    <a class="btn sm" href="/settings/pressure#sec-automatico" data-aioson-id="autoclean-configure">{t('auto_clean.widget.configure')}</a>
  </div>
</section>

<style>
  .widget-drill {
    color: inherit;
    text-decoration: none;
  }
  .widget-drill:hover b,
  .widget-drill:focus-visible b {
    text-decoration: underline;
  }
  .autoclean-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-2);
    margin-top: var(--s-3);
  }
</style>
