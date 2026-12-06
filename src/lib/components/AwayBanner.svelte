<script lang="ts">
  // Faixa "Modo ausente até HH:MM" no topo de todas as telas (AC-PG-35), com "Desligar" (AC-PG-37).
  import { awayUntilText, type AwayView } from '$lib/away';

  interface Props {
    away: AwayView;
    isBusy?: boolean;
    onTurnOff: () => void;
  }
  let { away, isBusy = false, onTurnOff }: Props = $props();
</script>

<div class="away-banner" role="status" data-aioson-id="away-banner">
  <svg class="i" aria-hidden="true"><use href="#i-moon" /></svg>
  <span>Modo ausente {awayUntilText(away)}. O app age sozinho dentro dos limites que você autorizou.</span>
  <button class="btn sm ghost" type="button" data-aioson-id="away-banner-off" disabled={isBusy} onclick={onTurnOff}>Desligar</button>
</div>
