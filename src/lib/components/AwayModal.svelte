<script lang="ts">
  // "Ligar o modo ausente" (AC-PG-35): a duração (2 h, 4 h, 8 h ou até eu voltar), o que o app pode e
  // não pode fazer (AC-PG-36) e o aviso quando o início com o Windows está desligado (BR-27). Nada liga
  // antes de "Ligar modo ausente"; "Cancelar" e Esc não fazem nada.
  import ConfirmModal from './ConfirmModal.svelte';
  import { AWAY_CAN, AWAY_NEVER, DURATIONS, NO_AUTOSTART_WARNING, untilPreview, type AwayDuration } from '$lib/away';

  interface Props {
    startWithWindows: boolean;
    nowMs: number;
    isBusy?: boolean;
    onConfirm: (duration: AwayDuration) => void;
    onCancel: () => void;
  }
  let { startWithWindows, nowMs, isBusy = false, onConfirm, onCancel }: Props = $props();

  let duration = $state<AwayDuration>('hours8');
</script>

<ConfirmModal
  title="Ligar o modo ausente"
  consequence="Escolha por quanto tempo. Se o app ou o Windows reiniciar, o modo continua até o fim."
  confirmLabel="Ligar modo ausente"
  tone="gate"
  intent="Você autoriza. Ele age só dentro destes limites."
  dataId="away-modal"
  {isBusy}
  onConfirm={() => onConfirm(duration)}
  {onCancel}
>
  <div class="seg dur" role="radiogroup" aria-label="Duração" data-aioson-id="away-durations">
    {#each DURATIONS as option (option.id)}
      <button
        type="button"
        role="radio"
        aria-checked={duration === option.id}
        data-duration={option.id}
        onclick={() => (duration = option.id)}>{option.label}</button
      >
    {/each}
  </div>
  <p class="dur-note" data-aioson-id="away-until-preview">{untilPreview(duration, nowMs)}</p>
  <ul class="can-list">
    {#each AWAY_CAN as line (line)}
      <li><svg class="i" aria-hidden="true"><use href="#i-check" /></svg>{line}</li>
    {/each}
    <li class="never"><svg class="i" aria-hidden="true"><use href="#i-x" /></svg>{AWAY_NEVER}</li>
  </ul>
  {#if !startWithWindows}
    <div class="banner warn" style="margin-top: var(--s-3)" role="note" data-aioson-id="away-no-autostart">
      <svg class="i" aria-hidden="true"><use href="#i-alert" /></svg>
      <div class="b-body"><p>{NO_AUTOSTART_WARNING}</p></div>
    </div>
  {/if}
</ConfirmModal>
