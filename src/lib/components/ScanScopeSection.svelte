<script lang="ts">
  // Escopo da varredura (AC-46): o catálogo embutido e as raízes extras, que só se adicionam ou
  // removem (o caminho é a identidade). O backend confere a RULE-14 e grava na hora.
  import { addScanRoot, removeScanRoot, type SettingsView } from '$lib/api';
  import { settingsView } from '$lib/app-state';
  import { maskPath, validateRootInput } from '$lib/settings-validation';
  import { showToast } from '$lib/toasts';
  import SettingsField from './SettingsField.svelte';

  let { view }: { view: SettingsView } = $props();

  const CATALOG = [
    'C:\\dev\\** (target, node_modules, dist, coverage, release-artifacts protegido)',
    '%LOCALAPPDATA%\\pnpm, ms-playwright, Temp',
    '%USERPROFILE%\\.cargo\\registry, .rustup\\toolchains',
    '%USERPROFILE%\\.codex\\sessions, .claude\\projects (sem memory\\)',
    'C:\\Windows\\Temp, SoftwareDistribution\\Download (pede admin)',
    'C:\\WSL\\DockerDesktopData (fluxo do Docker)',
  ];

  let newRoot = $state('');
  let error = $state<string | null>(null);
  let isBusy = $state(false);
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
      showToast('Raiz adicionada ao escopo.');
    } catch (reason) {
      error = String(reason);
    } finally {
      isBusy = false;
    }
  }

  async function remove(root: string) {
    try {
      settingsView.set(await removeScanRoot(root));
      showToast('Raiz removida do escopo.');
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    }
  }
</script>

<section class="cfg-sec" id="sec-escopo">
  <h2>Escopo da varredura</h2>
  <p>O catálogo embutido cobre os locais abaixo. Raízes extras entram na busca por target, node_modules e saídas de build.</p>
  <ul class="path-list" aria-label="Catálogo embutido">
    {#each CATALOG as location (location)}
      <li><svg class="i" aria-hidden="true"><use href="#i-folder" /></svg>{location}<span class="why">embutido</span></li>
    {/each}
  </ul>
  <ul class="path-list" aria-label="Raízes extras" data-aioson-id="scan-roots">
    {#each view.settings.scanRoots as root (root.toLowerCase())}
      <li data-root={root}>
        <svg class="i" aria-hidden="true"><use href="#i-folder" /></svg>{root}
        {#if isDefault(root)}
          <span class="why">padrão</span>
        {:else}
          <button type="button" class="btn ghost sm" style="margin-left:auto" onclick={() => remove(root)}>Remover</button>
        {/if}
      </li>
    {/each}
  </ul>
  <div class="add-row">
    <SettingsField
      id="newRoot"
      label="Adicionar raiz"
      help="Pasta existente no C:, fora de Windows, Program Files e AppData, ex.: C:\projetos"
      placeholder="C:\projetos"
      value={newRoot}
      {error}
      onInput={(raw) => {
        newRoot = maskPath(raw);
        error = null;
        return newRoot;
      }}
    />
    <button type="button" class="btn zinco" style="margin-top:24px" disabled={isBusy} onclick={add}>Adicionar</button>
  </div>
</section>
