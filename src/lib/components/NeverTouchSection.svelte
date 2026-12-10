<script lang="ts">
  // "Nunca tocar" (AC-PG-52, RULE-01): os embutidos com cadeado e sem "Remover"; os itens do dono
  // (executável, pasta ou "{executável} em {pasta}") só se adicionam ou removem. "Adicionar" usa a
  // máscara de caminho de Configurações; "Remover" confirma no modal (RULE-15).
  import { t } from '$lib/i18n.svelte';
  import {
    addNeverTouch,
    maskNeverTouch,
    neverTouchKey,
    neverTouchLabel,
    removeNeverTouch,
    validateNeverTouch,
    type NeverTouchItem,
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
  let removing = $state<NeverTouchItem | null>(null);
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
      showToast(t('never_touch.toast.added', { value }));
    } catch (reason) {
      error = String(reason);
    } finally {
      isBusy = false;
    }
  }

  async function confirmRemove() {
    if (!removing) return;
    isRemoving = true;
    const item = removing;
    try {
      onChange(await removeNeverTouch(neverTouchKey(item)));
      showToast(t('never_touch.toast.removed', { label: neverTouchLabel(item) }));
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    } finally {
      isRemoving = false;
      removing = null;
    }
  }
</script>

<section class="cfg-sec" id="sec-nunca-tocar">
  <h2>{t('never_touch.title')}</h2>
  <p>{t('never_touch.body')}</p>
  <ul class="path-list" aria-label={t('never_touch.title')} data-aioson-id="never-touch-list">
    {#each view.builtins as builtin (builtin.label)}
      <li data-builtin="true">
        <span>{builtin.label}</span>
        <span class="lock-note"><svg class="i" aria-hidden="true"><use href="#i-lock" /></svg>{builtin.why}</span>
      </li>
    {/each}
    {#each view.config.neverTouch as item (neverTouchKey(item).toLowerCase())}
      {@const label = neverTouchLabel(item)}
      <li data-never-touch={label}>
        <span>{label}</span>
        <span class="why">{t('never_touch.added_by_you')}</span>
        <button type="button" class="btn ghost sm" aria-label={t('never_touch.remove_aria', { label })} onclick={() => (removing = item)}>
          <svg class="i" aria-hidden="true"><use href="#i-x" /></svg>{t('never_touch.remove')}
        </button>
      </li>
    {/each}
  </ul>
  <div class="add-row">
    <SettingsField
      id="neverTouch"
      label={t('never_touch.add_label')}
      help={t('never_touch.add_help')}
      placeholder={t('never_touch.add_placeholder')}
      maxlength={160}
      value={draft}
      {error}
      onInput={(raw) => {
        draft = maskNeverTouch(raw);
        error = null;
        return draft;
      }}
    />
    <button type="button" class="btn zinco" style="margin-top:24px" disabled={isBusy} onclick={add}>{t('never_touch.add')}</button>
  </div>
</section>

{#if removing}
  <ConfirmModal
    title={t('never_touch.confirm.title', { label: neverTouchLabel(removing) })}
    consequence={t('never_touch.confirm.consequence')}
    confirmLabel={t('never_touch.confirm.confirm')}
    tone="danger"
    dataId="confirm-never-touch-remove"
    isBusy={isRemoving}
    onConfirm={confirmRemove}
    onCancel={() => (removing = null)}
  />
{/if}
