<script lang="ts">
  // "Nunca tocar" (AC-PG-52, RULE-01): os embutidos com cadeado e sem "Remover"; os itens do dono
  // (executável, pasta ou "{executável} em {pasta}") só se adicionam ou removem. "Adicionar" usa a
  // máscara de caminho de Configurações; "Remover" confirma no modal (RULE-15).
  import {
    addNeverTouch,
    maskNeverTouch,
    neverTouchLabel,
    removeNeverTouch,
    validateNeverTouch,
    type PressureSettingsView,
  } from '$lib/pressure-settings';
  import { showToast } from '$lib/toasts';
  import ConfirmModal from './ConfirmModal.svelte';
  import SettingsField from './SettingsField.svelte';

  interface Props {
    view: PressureSettingsView;
    onChange: (view: PressureSettingsView) => void;
  }
  let { view, onChange }: Props = $props();

  let draft = $state('');
  let error = $state<string | null>(null);
  let isBusy = $state(false);
  let removing = $state<string | null>(null);
  let isRemoving = $state(false);

  async function add() {
    const local = validateNeverTouch(draft, view.config.neverTouch);
    if (local) {
      error = local;
      return;
    }
    isBusy = true;
    const value = draft.trim();
    try {
      onChange(await addNeverTouch(value));
      draft = '';
      error = null;
      showToast(`"${value}" entrou em "nunca tocar".`);
    } catch (reason) {
      error = String(reason);
    } finally {
      isBusy = false;
    }
  }

  async function confirmRemove() {
    if (!removing) return;
    isRemoving = true;
    const label = removing;
    try {
      onChange(await removeNeverTouch(label));
      showToast(`"${label}" saiu da lista.`);
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    } finally {
      isRemoving = false;
      removing = null;
    }
  }
</script>

<section class="cfg-sec" id="sec-nunca-tocar">
  <h2>Nunca tocar</h2>
  <p>Nunca são pausados nem encerrados, nem na emergência. O freio continua permitido.</p>
  <ul class="path-list" aria-label="Nunca tocar" data-aioson-id="never-touch-list">
    {#each view.builtins as builtin (builtin.label)}
      <li data-builtin="true">
        <span>{builtin.label}</span>
        <span class="lock-note"><svg class="i" aria-hidden="true"><use href="#i-lock" /></svg>{builtin.why}</span>
      </li>
    {/each}
    {#each view.config.neverTouch as item (neverTouchLabel(item).toLowerCase())}
      {@const label = neverTouchLabel(item)}
      <li data-never-touch={label}>
        <span>{label}</span>
        <span class="why">adicionado por você</span>
        <button type="button" class="btn ghost sm" aria-label="Remover {label}" onclick={() => (removing = label)}>
          <svg class="i" aria-hidden="true"><use href="#i-x" /></svg>Remover
        </button>
      </li>
    {/each}
  </ul>
  <div class="add-row">
    <SettingsField
      id="neverTouch"
      label="Adicionar executável ou pasta"
      help="Executável pelo nome ou pasta absoluta, ex.: redis-server.exe ou C:\dev\meu-projeto"
      placeholder="redis-server.exe ou C:\dev\meu-projeto"
      maxlength={160}
      value={draft}
      {error}
      onInput={(raw) => {
        draft = maskNeverTouch(raw);
        error = null;
        return draft;
      }}
    />
    <button type="button" class="btn zinco" style="margin-top:24px" disabled={isBusy} onclick={add}>Adicionar</button>
  </div>
</section>

{#if removing}
  <ConfirmModal
    title="Tirar {removing} de &quot;nunca tocar&quot;?"
    consequence="A escada volta a poder pausar e encerrar esse item quando a memória estiver crítica. Dá para adicionar de novo."
    confirmLabel="Remover de nunca tocar"
    tone="danger"
    dataId="confirm-never-touch-remove"
    isBusy={isRemoving}
    onConfirm={confirmRemove}
    onCancel={() => (removing = null)}
  />
{/if}
