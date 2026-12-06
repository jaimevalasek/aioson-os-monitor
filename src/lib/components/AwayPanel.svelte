<script lang="ts">
  // Painel do modo ausente na Saúde: desligado, "Estou saindo…" (em ouro) e "Último relatório";
  // ligado, até quando, desde quando, "Ver relatório" e "Desligar" (AC-PG-35, AC-PG-37).
  import { awayUntilText, DURATIONS, type AwayView } from '$lib/away';
  import { formatClock } from '$lib/format';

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
      <span class="eyebrow" style="color: var(--ouro-ink)">modo ausente · ligado</span>
      <div class="a-title">
        {away.untilMs === null ? 'Até você voltar' : `${awayUntilText(away).replace('até', 'Até')} (${label})`}, ligado desde {formatClock(away.startedAtMs)}.
        Continua ligado se o app ou o Windows reiniciar.
      </div>
      <p class="soft" style="margin: 0; font-size: var(--t-13)">Quando você mexer no teclado ou no mouse, o app mostra o que fez e pergunta se desliga.</p>
    </div>
    <div class="a-actions">
      <a class="btn" href="/health/report"><svg class="i" aria-hidden="true"><use href="#i-note" /></svg>Ver relatório</a>
      <button class="btn" type="button" data-aioson-id="away-off" disabled={isBusy} onclick={onTurnOff}>Desligar</button>
    </div>
  </section>
{:else}
  <section class="panel span-12 away" data-on="false" data-aioson-id="away-panel">
    <div>
      <span class="eyebrow">modo ausente · desligado</span>
      <div class="a-title">Vai sair ou dormir com o Play implementando?</div>
      <p class="soft" style="margin: 0; font-size: var(--t-13)">
        Ligue antes de sair. O app passa a pausar, encerrar o que está esquecido e agir na emergência sem pedir você, e mostra tudo no
        relatório quando você voltar.
      </p>
    </div>
    <div class="a-actions">
      {#if away}<a class="btn ghost" href="/health/report">Último relatório</a>{/if}
      <button class="btn gate" type="button" data-aioson-id="away-open" onclick={onOpen}
        ><svg class="i" aria-hidden="true"><use href="#i-moon" /></svg>Estou saindo…</button
      >
    </div>
  </section>
{/if}
