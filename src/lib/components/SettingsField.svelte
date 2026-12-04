<script lang="ts">
  // Campo da tela Configurações (regra de máscaras e validação): a máscara age ao digitar, o erro
  // aparece no campo com `aria-invalid` e `aria-describedby`, e há os estados válido e verificando.
  interface Props {
    id: string;
    label: string;
    help: string;
    value: string;
    /** Aplica a máscara ao texto digitado e devolve o texto mascarado. */
    onInput: (raw: string) => string;
    onBlur?: () => void;
    unit?: string;
    error?: string | null;
    ok?: string | null;
    loading?: string | null;
    inputmode?: 'decimal' | 'numeric' | 'text';
    maxlength?: number;
    placeholder?: string;
  }
  let {
    id,
    label,
    help,
    value,
    onInput,
    onBlur,
    unit = '',
    error = null,
    ok = null,
    loading = null,
    inputmode = 'text',
    maxlength = 240,
    placeholder = '',
  }: Props = $props();

  function handleInput(event: Event & { currentTarget: HTMLInputElement }) {
    const input = event.currentTarget;
    const raw = input.value;
    const masked = onInput(raw);
    if (masked !== raw) {
      // Mantém o cursor no lugar quando a máscara tira ou troca caracteres.
      const caret = Math.max(0, (input.selectionStart ?? masked.length) - (raw.length - masked.length));
      input.value = masked;
      input.setSelectionRange(caret, caret);
    }
  }
</script>

<div class="field">
  <label for="f-{id}">{label}</label>
  <div class="input" class:is-error={error} class:is-valid={!error && ok} class:is-loading={!error && !ok && loading}>
    <input
      id="f-{id}"
      type="text"
      {inputmode}
      autocomplete="off"
      spellcheck={inputmode === 'text' ? false : undefined}
      {maxlength}
      {placeholder}
      {value}
      aria-invalid={error ? 'true' : 'false'}
      aria-describedby="h-{id}"
      oninput={handleInput}
      onblur={() => onBlur?.()}
    />
    {#if unit}<span class="unit">{unit}</span>{/if}
  </div>
  {#if error}
    <span class="err-msg" id="h-{id}" role="alert"><svg class="i" aria-hidden="true"><use href="#i-alert" /></svg>{error}</span>
  {:else if loading}
    <span class="load-msg" id="h-{id}">{loading}</span>
  {:else if ok}
    <span class="ok-msg" id="h-{id}"><svg class="i" aria-hidden="true"><use href="#i-check" /></svg>{ok}</span>
  {:else}
    <span class="help" id="h-{id}">{help}</span>
  {/if}
</div>
