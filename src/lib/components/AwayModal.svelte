<script lang="ts">
  // "Ligar o modo ausente" (AC-PG-35): a duração (2 h, 4 h, 8 h ou até eu voltar), o que o app pode e
  // não pode fazer (AC-PG-36) e o aviso quando o início com o Windows está desligado (BR-27). Nada liga
  // antes de "Ligar modo ausente"; "Cancelar" e Esc não fazem nada.
  import ConfirmModal from './ConfirmModal.svelte';
  import { AWAY_CAN, DURATIONS, untilPreview, type AwayDuration } from '$lib/away';
  import { t } from '$lib/i18n.svelte';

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
  title={t('away.modal.title')}
  consequence={t('away.modal.consequence')}
  confirmLabel={t('away.modal.confirm')}
  tone="gate"
  intent={t('away.modal.intent')}
  dataId="away-modal"
  {isBusy}
  onConfirm={() => onConfirm(duration)}
  {onCancel}
>
  <div class="seg dur" role="radiogroup" aria-label={t('away.modal.duration')} data-aioson-id="away-durations">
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
    <li class="never"><svg class="i" aria-hidden="true"><use href="#i-x" /></svg>{t('away.never')}</li>
  </ul>
  {#if !startWithWindows}
    <div class="banner warn" style="margin-top: var(--s-3)" role="note" data-aioson-id="away-no-autostart">
      <svg class="i" aria-hidden="true"><use href="#i-alert" /></svg>
      <div class="b-body"><p>{t('away.no_autostart_warning')}</p></div>
    </div>
  {/if}
</ConfirmModal>
