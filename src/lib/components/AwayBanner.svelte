<script lang="ts">
  // Faixa "Modo ausente até HH:MM" no topo de todas as telas (AC-PG-35), com "Desligar" (AC-PG-37).
  import { awayUntilText, type AwayView } from '$lib/away';
  import { t } from '$lib/i18n.svelte';

  interface Props {
    away: AwayView;
    isBusy?: boolean;
    onTurnOff: () => void;
  }
  let { away, isBusy = false, onTurnOff }: Props = $props();
</script>

<div class="away-banner" role="status" data-aioson-id="away-banner">
  <svg class="i" aria-hidden="true"><use href="#i-moon" /></svg>
  <span>{t('away.banner.text', { until: awayUntilText(away) })}</span>
  <button class="btn sm ghost" type="button" data-aioson-id="away-banner-off" disabled={isBusy} onclick={onTurnOff}>{t('away.turn_off')}</button>
</div>
