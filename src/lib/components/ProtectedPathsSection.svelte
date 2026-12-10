<script lang="ts">
  // Caminhos protegidos (AC-46, RULE-04): as proteções embutidas, marcadas "embutido" e sem remover,
  // e os caminhos do usuário (pasta ou padrão com curinga), que só se adicionam ou removem.
  // Remover abre o modal de confirmação (RULE-13, AC-56).
  import { addProtectedPath, removeProtectedPath, type SettingsView } from '$lib/api';
  import { settingsView } from '$lib/app-state';
  import { autoCleanOn, unprotectConsequence } from '$lib/auto-clean';
  import { t } from '$lib/i18n.svelte';
  import { maskPath, validateProtectedInput } from '$lib/settings-validation';
  import { showToast } from '$lib/toasts';
  import ConfirmModal from './ConfirmModal.svelte';
  import SettingsField from './SettingsField.svelte';

  let { view }: { view: SettingsView } = $props();

  let newPath = $state('');
  let error = $state<string | null>(null);
  let isBusy = $state(false);
  let removing = $state<string | null>(null);
  let isRemoving = $state(false);

  async function add() {
    const local = validateProtectedInput(newPath);
    if (local) {
      error = local;
      return;
    }
    isBusy = true;
    try {
      settingsView.set(await addProtectedPath(newPath.trim()));
      newPath = '';
      error = null;
      showToast(t('settings.protected.added_toast'));
    } catch (reason) {
      error = String(reason);
    } finally {
      isBusy = false;
    }
  }

  async function confirmRemove() {
    if (!removing) return;
    isRemoving = true;
    try {
      settingsView.set(await removeProtectedPath(removing));
      showToast(t('settings.protected.removed_toast'));
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    } finally {
      isRemoving = false;
      removing = null;
    }
  }
</script>

<section class="cfg-sec" id="sec-protecao">
  <h2>{t('settings.protected.heading')}</h2>
  <p>{t('settings.protected.intro')}</p>
  <ul class="path-list" aria-label={t('settings.protected.list_aria')} data-aioson-id="protected-list">
    {#each view.builtinProtections as builtin (builtin.path)}
      <li data-protected={builtin.path} data-builtin="true">
        <svg class="i" aria-hidden="true"><use href="#i-lock" /></svg>{builtin.path}<span class="why">{t('settings.protected.builtin_why', { why: builtin.why })}</span>
      </li>
    {/each}
    {#each view.settings.protectedPaths as path (path.toLowerCase())}
      <li data-protected={path}>
        <svg class="i" aria-hidden="true"><use href="#i-lock" /></svg>{path}<span class="why">{t('settings.protected.added_by_you')}</span>
        <button type="button" class="btn ghost sm" aria-label={t('settings.protected.remove_aria', { path })} onclick={() => (removing = path)}
          >{t('settings.protected.remove')}</button
        >
      </li>
    {/each}
  </ul>
  <div class="add-row">
    <SettingsField
      id="newProtected"
      label={t('settings.protected.add_label')}
      help={t('settings.protected.add_help')}
      placeholder="C:\dev\*\backups"
      value={newPath}
      {error}
      onInput={(raw) => {
        newPath = maskPath(raw);
        error = null;
        return newPath;
      }}
    />
    <button type="button" class="btn zinco" style="margin-top:24px" disabled={isBusy} onclick={add}>{t('settings.protected.add')}</button>
  </div>
</section>

{#if removing}
  <ConfirmModal
    title={t('settings.protected.confirm_title', { path: removing })}
    consequence={unprotectConsequence($autoCleanOn)}
    confirmLabel={t('settings.protected.confirm')}
    tone="danger"
    dataId="confirm-unprotect"
    isBusy={isRemoving}
    onConfirm={confirmRemove}
    onCancel={() => (removing = null)}
  />
{/if}
