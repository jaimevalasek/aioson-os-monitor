<script lang="ts">
  // Escopo da varredura (AC-46): o catálogo embutido e as raízes extras, que só se adicionam ou
  // removem (o caminho é a identidade). O backend confere a RULE-14 e grava na hora.
  import { addScanRoot, removeScanRoot, type SettingsView } from '$lib/api';
  import { settingsView } from '$lib/app-state';
  import { t } from '$lib/i18n.svelte';
  import { maskPath, validateRootInput } from '$lib/settings-validation';
  import { showToast } from '$lib/toasts';
  import ConfirmModal from './ConfirmModal.svelte';
  import SettingsField from './SettingsField.svelte';

  let { view }: { view: SettingsView } = $props();

  const CATALOG = $derived(
    ['catalog_dev', 'catalog_localappdata', 'catalog_cargo', 'catalog_agents', 'catalog_windows', 'catalog_docker'].map((key) =>
      t(`settings.scope.${key}`),
    ),
  );

  let newRoot = $state('');
  let error = $state<string | null>(null);
  let isBusy = $state(false);
  let removing = $state<string | null>(null);
  const isDefault = (root: string) => root.toLowerCase() === view.defaultRoot.toLowerCase();

  async function add() {
    const local = validateRootInput(newRoot);
    if (local) {
      error = local;
      return;
    }
    isBusy = true;
    try {
      settingsView.set(await addScanRoot(newRoot.trim()));
      newRoot = '';
      error = null;
      showToast(t('settings.scope.added_toast'));
    } catch (reason) {
      error = String(reason);
    } finally {
      isBusy = false;
    }
  }

  async function confirmRemove() {
    if (!removing || isBusy) return;
    isBusy = true;
    try {
      settingsView.set(await removeScanRoot(removing));
      showToast(t('settings.scope.removed_toast'));
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    } finally {
      removing = null;
      isBusy = false;
    }
  }
</script>

<section class="cfg-sec" id="sec-escopo">
  <h2>{t('settings.scope.heading')}</h2>
  <p>{t('settings.scope.intro')}</p>
  <ul class="path-list" aria-label={t('settings.scope.catalog_aria')}>
    {#each CATALOG as location (location)}
      <li><svg class="i" aria-hidden="true"><use href="#i-folder" /></svg>{location}<span class="why">{t('settings.scope.builtin')}</span></li>
    {/each}
  </ul>
  <ul class="path-list" aria-label={t('settings.scope.roots_aria')} data-aioson-id="scan-roots">
    {#each view.settings.scanRoots as root (root.toLowerCase())}
      <li data-root={root}>
        <svg class="i" aria-hidden="true"><use href="#i-folder" /></svg>{root}
        {#if isDefault(root)}
          <span class="why">{t('settings.scope.default_root')}</span>
        {:else}
          <button type="button" class="btn ghost sm" style="margin-left:auto" disabled={isBusy} onclick={() => (removing = root)}>{t('settings.scope.remove')}</button>
        {/if}
      </li>
    {/each}
  </ul>
  <div class="add-row">
    <SettingsField
      id="newRoot"
      label={t('settings.scope.add_label')}
      help={t('settings.scope.add_help')}
      placeholder={t('settings.scope.add_placeholder')}
      value={newRoot}
      {error}
      onInput={(raw) => {
        newRoot = maskPath(raw);
        error = null;
        return newRoot;
      }}
    />
    <button type="button" class="btn zinco" style="margin-top:24px" disabled={isBusy} onclick={add}>{t('settings.scope.add')}</button>
  </div>
</section>

{#if removing}
  <ConfirmModal
    title={t('settings.scope.confirm_title', { path: removing })}
    consequence={t('settings.scope.confirm_consequence')}
    confirmLabel={t('settings.scope.confirm')}
    tone="danger"
    dataId="confirm-remove-root"
    {isBusy}
    onConfirm={confirmRemove}
    onCancel={() => (removing = null)}
  />
{/if}
