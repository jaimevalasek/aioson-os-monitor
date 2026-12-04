<script lang="ts">
  // Caminhos protegidos (AC-46, RULE-04): as proteções embutidas, marcadas "embutido" e sem remover,
  // e os caminhos do usuário (pasta ou padrão com curinga), que só se adicionam ou removem.
  // Remover abre o modal de confirmação (RULE-13, AC-56).
  import { addProtectedPath, removeProtectedPath, type SettingsView } from '$lib/api';
  import { settingsView } from '$lib/app-state';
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
      showToast('Caminho protegido.');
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
      showToast('Proteção removida.');
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    } finally {
      isRemoving = false;
      removing = null;
    }
  }
</script>

<section class="cfg-sec" id="sec-protecao">
  <h2>Caminhos protegidos</h2>
  <p>Nunca aparecem como selecionáveis. "Ignorar sempre" na revisão adiciona aqui.</p>
  <ul class="path-list" aria-label="Caminhos protegidos" data-aioson-id="protected-list">
    {#each view.builtinProtections as builtin (builtin.path)}
      <li data-protected={builtin.path} data-builtin="true">
        <svg class="i" aria-hidden="true"><use href="#i-lock" /></svg>{builtin.path}<span class="why">{builtin.why} · embutido</span>
      </li>
    {/each}
    {#each view.settings.protectedPaths as path (path.toLowerCase())}
      <li data-protected={path}>
        <svg class="i" aria-hidden="true"><use href="#i-lock" /></svg>{path}<span class="why">adicionado por você</span>
        <button type="button" class="btn ghost sm" aria-label="Remover a proteção de {path}" onclick={() => (removing = path)}>Remover</button>
      </li>
    {/each}
  </ul>
  <div class="add-row">
    <SettingsField
      id="newProtected"
      label="Proteger caminho"
      help="Caminho absoluto ou padrão com *, ex.: C:\dev\*\backups ou **\.git"
      placeholder="C:\dev\*\backups"
      value={newPath}
      {error}
      onInput={(raw) => {
        newPath = maskPath(raw);
        error = null;
        return newPath;
      }}
    />
    <button type="button" class="btn zinco" style="margin-top:24px" disabled={isBusy} onclick={add}>Proteger</button>
  </div>
</section>

{#if removing}
  <ConfirmModal
    title="Remover a proteção de {removing}?"
    consequence="Itens nesse caminho voltam a aparecer na revisão com a categoria da regra. Nada é apagado sem você confirmar um lote, e dá para proteger de novo."
    confirmLabel="Remover proteção"
    tone="danger"
    dataId="confirm-unprotect"
    isBusy={isRemoving}
    onConfirm={confirmRemove}
    onCancel={() => (removing = null)}
  />
{/if}
