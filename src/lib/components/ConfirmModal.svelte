<script lang="ts">
  // Modal de confirmação único do app (RULE-13, AC-56): título com ação e objeto, linha de
  // consequência que diz se dá para desfazer, botão com o verbo e "Cancelar". O foco fica preso,
  // começa no "Cancelar" e volta ao controle de origem; Esc e o clique fora cancelam.
  import { onMount, type Snippet } from 'svelte';
  import { t } from '$lib/i18n.svelte';

  interface Props {
    title: string;
    consequence: string;
    confirmLabel: string;
    /** Estilo do botão de confirmar (`gate` no lote, `solid-danger` em exclusões, …). */
    tone?: 'gate' | 'danger' | 'solid-danger' | 'solid-zinco';
    /** Frase à esquerda dos botões, na voz humana. */
    intent?: string;
    /** Enquanto a ação confirmada é enviada, o botão de confirmar fica desabilitado. */
    isBusy?: boolean;
    /** O modal ainda espera uma escolha (nenhuma opção marcada, confirmação pendente). */
    isConfirmDisabled?: boolean;
    dataId?: string;
    /** Rótulo do botão que fecha sem agir ("Manter ligado" no resumo da volta). */
    cancelLabel?: string;
    /** Só o botão de confirmar ("Entendi" no guia da IA): não há o que cancelar; Esc ainda fecha. */
    isCancelHidden?: boolean;
    returnFocus?: HTMLElement;
    onConfirm: () => void;
    onCancel: () => void;
    children?: Snippet;
    /** Ação à esquerda dos botões, no lugar da frase (um link "Ver relatório"). */
    secondary?: Snippet;
  }
  let {
    title,
    consequence,
    confirmLabel,
    tone = 'gate',
    intent = '',
    isBusy = false,
    isConfirmDisabled = false,
    dataId = 'confirm-modal',
    cancelLabel,
    isCancelHidden = false,
    returnFocus,
    onConfirm,
    onCancel,
    children,
    secondary,
  }: Props = $props();

  const uid = $props.id();
  let dialog = $state<HTMLDivElement>();
  let cancelButton = $state<HTMLButtonElement>();
  let confirmButton = $state<HTMLButtonElement>();

  onMount(() => {
    const origin = returnFocus ?? document.activeElement;
    (isCancelHidden ? confirmButton : cancelButton)?.focus();
    return () => {
      if (origin instanceof HTMLElement && document.body.contains(origin)) origin.focus();
    };
  });

  function focusables(): HTMLElement[] {
    if (!dialog) return [];
    return [...dialog.querySelectorAll<HTMLElement>('button, a[href], input, select, textarea, [tabindex]:not([tabindex="-1"])')].filter(
      (el) => !el.hasAttribute('disabled'),
    );
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      if (!isBusy) onCancel();
      return;
    }
    if (event.key !== 'Tab') return;
    const items = focusables();
    if (items.length === 0) return;
    const index = items.indexOf(document.activeElement as HTMLElement);
    if (event.shiftKey && index <= 0) {
      event.preventDefault();
      items[items.length - 1].focus();
    } else if (!event.shiftKey && (index === -1 || index === items.length - 1)) {
      event.preventDefault();
      items[0].focus();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- O clique fora do modal é atalho de "Cancelar"; pelo teclado, Esc faz o mesmo. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(event) => event.target === event.currentTarget && !isBusy && onCancel()}>
  <div
    class="modal"
    role="dialog"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    aria-describedby="{uid}-conseq"
    data-aioson-id={dataId}
    bind:this={dialog}
  >
    <h2 id="{uid}-title">{title}</h2>
    <p class="conseq" id="{uid}-conseq">{consequence}</p>
    {@render children?.()}
    <div class="m-actions">
      {#if secondary}{@render secondary()}{:else}<span class="intent-line voice-human">{intent}</span>{/if}
      <div class="right">
        {#if !isCancelHidden}
          <button class="btn" type="button" data-aioson-id="confirm-cancel" bind:this={cancelButton} disabled={isBusy} onclick={onCancel}>{cancelLabel ?? t('confirm.cancel')}</button>
        {/if}
        <button
          class="btn {tone}"
          type="button"
          data-aioson-id="confirm-run"
          disabled={isBusy || isConfirmDisabled}
          aria-busy={isBusy}
          bind:this={confirmButton}
          onclick={onConfirm}
          >{confirmLabel}</button
        >
      </div>
    </div>
  </div>
</div>
