<script lang="ts">
  // Painel do modo ausente na Saúde: desligado, "Estou saindo…" (em ouro) e "Último relatório";
  // ligado, até quando, desde quando, "Ver relatório" e "Desligar" (AC-PG-35, AC-PG-37).
  import { DURATIONS, type AwayView } from '$lib/away';
  import { formatClock } from '$lib/format';
  import { t } from '$lib/i18n.svelte';

  interface Props {
    away: AwayView | null;
    isBusy?: boolean;
    onOpen: () => void;
    onTurnOff: () => void;
  }
  let { away, isBusy = false, onOpen, onTurnOff }: Props = $props();

  const on = $derived(away?.on ?? false);
  const label = $derived(DURATIONS.find((d) => d.id === away?.duration)?.label ?? '');
</script>

{#if away && on}
  <section class="panel span-12 away" data-on="true" data-aioson-id="away-panel" data-state="away">
    <div>
      <span class="eyebrow" style="color: var(--ouro-ink)">{t('away.panel.eyebrow_on')}</span>
      <div class="a-title">
        {t('away.panel.on_since', {
          until: away.untilMs === null ? t('away.panel.until_return') : t('away.panel.until_clock', { clock: formatClock(away.untilMs), duration: label }),
          clock: formatClock(away.startedAtMs),
        })}
        {t('away.panel.survives_restart')}
      </div>
      <p class="soft" style="margin: 0; font-size: var(--t-13)">{t('away.panel.on_hint')}</p>
    </div>
    <div class="a-actions">
      <a class="btn" href="/health/report"><svg class="i" aria-hidden="true"><use href="#i-note" /></svg>{t('away.view_report')}</a>
      <button class="btn" type="button" data-aioson-id="away-off" disabled={isBusy} onclick={onTurnOff}>{t('away.turn_off')}</button>
    </div>
  </section>
{:else}
  <section class="panel span-12 away" data-on="false" data-aioson-id="away-panel">
    <div>
      <span class="eyebrow">{t('away.panel.eyebrow_off')}</span>
      <div class="a-title">{t('away.panel.off_title')}</div>
      <p class="soft" style="margin: 0; font-size: var(--t-13)">{t('away.panel.off_body')}</p>
    </div>
    <div class="a-actions">
      {#if away}<a class="btn ghost" href="/health/report">{t('away.panel.last_report')}</a>{/if}
      <button class="btn gate" type="button" data-aioson-id="away-open" onclick={onOpen}
        ><svg class="i" aria-hidden="true"><use href="#i-moon" /></svg>{t('away.leaving')}</button
      >
    </div>
  </section>
{/if}
