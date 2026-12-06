<script lang="ts">
  // Configurações (AC-44, AC-45, AC-46): campos com máscara e validação ao sair do campo e ao
  // salvar; "Salvar configurações" grava em %APPDATA% e aplica sem reiniciar; raízes, caminhos
  // protegidos e tema gravam na hora. A regra de segurança nomeia a exceção da limpeza automática
  // do regenerável quando ela está ligada (AC-PG-54).
  import { onMount, tick } from 'svelte';
  import { checkQuarantineDir, getAiCalls, getSettings, saveSettings, setTheme, type AiCalls, type SaveSettingsError, type Theme } from '$lib/api';
  import { settingsView } from '$lib/app-state';
  import { autoCleanOn, settingsSafety } from '$lib/auto-clean';
  import ProtectedPathsSection from '$lib/components/ProtectedPathsSection.svelte';
  import ScanScopeSection from '$lib/components/ScanScopeSection.svelte';
  import SettingsField from '$lib/components/SettingsField.svelte';
  import { bytesToGb, formatClock, formatGbNumber } from '$lib/format';
  import {
    FORM_FIELDS,
    MAX_LENGTH,
    draftFromForm,
    formFromSettings,
    maskField,
    validateField,
    validateForm,
    type FieldErrors,
    type FieldId,
    type SettingsForm,
  } from '$lib/settings-validation';
  import { showToast } from '$lib/toasts';

  const PROVIDERS = [
    { id: 'claude', title: 'Claude Code', detail: 'padrão' },
    { id: 'codex', title: 'Codex', detail: 'alternativa' },
    { id: 'none', title: 'Sem IA', detail: 'só as explicações fixas das regras' },
  ] as const;
  const SECTIONS = [
    ['limites', 'Limites e leitura'],
    ['ia', 'Revisão por IA'],
    ['escopo', 'Escopo da varredura'],
    ['protecao', 'Caminhos protegidos'],
    ['quarentena', 'Quarentena'],
    ['app', 'App'],
  ] as const;

  const view = $derived($settingsView);
  let form = $state<SettingsForm | null>(null);
  let errors = $state<FieldErrors>({});
  let quarantineOk = $state<string | null>(null);
  let quarantineChecking = $state<string | null>(null);
  let savedNote = $state('');
  let isSaving = $state(false);
  // A chamada mostrada é o argv que o backend usa de fato (AC-16).
  let aiCalls = $state<AiCalls | null>(null);
  const call = $derived(form && aiCalls ? aiCalls[form.aiProvider] : '');

  onMount(() => {
    getSettings().then((loaded) => {
      settingsView.set(loaded);
      form = formFromSettings(loaded.settings);
    });
    getAiCalls().then((calls) => (aiCalls = calls), () => undefined);
  });

  function setError(id: FieldId, message: string | null) {
    const { [id]: _, ...rest } = errors;
    errors = message ? { ...rest, [id]: message } : rest;
  }

  function onInput(id: FieldId, raw: string): string {
    const masked = maskField(id, raw);
    if (!form) return masked;
    form[id] = masked;
    if (id === 'quarantineDir') quarantineOk = null;
    if (errors[id] && !validateField(id, form)) setError(id, null);
    return masked;
  }

  function onBlur(id: FieldId) {
    if (!form) return;
    const error = validateField(id, form);
    setError(id, error);
    // O crítico depende do aviso: mudar o aviso revalida o crítico.
    if (id === 'warningGb' && form.criticalGb) setError('criticalGb', validateField('criticalGb', form));
    if (id === 'quarantineDir' && !error) checkQuarantine(form.quarantineDir);
  }

  async function checkQuarantine(path: string) {
    const drive = path.slice(0, 2);
    quarantineChecking = `verificando ${drive}…`;
    try {
      const free = await checkQuarantineDir(path);
      if (form?.quarantineDir === path) quarantineOk = `Pasta acessível · ${formatGbNumber(bytesToGb(free))} GB livres no ${drive}`;
    } catch (reason) {
      if (form?.quarantineDir === path) setError('quarantineDir', String(reason));
    } finally {
      quarantineChecking = null;
    }
  }

  async function focusFirstError() {
    await tick();
    document.querySelector<HTMLInputElement>('.input.is-error input')?.focus();
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!form) return;
    errors = validateForm(form);
    if (Object.keys(errors).length > 0) return focusFirstError();
    isSaving = true;
    try {
      const saved = await saveSettings(draftFromForm(form));
      settingsView.set(saved);
      form = formFromSettings(saved.settings);
      savedNote = `salvo às ${formatClock(Date.now())}`;
      showToast('Configurações salvas.');
    } catch (reason) {
      const refusal = reason as SaveSettingsError;
      if (refusal?.fields?.length) {
        errors = Object.fromEntries(refusal.fields.map((f) => [f.field, f.message]));
        focusFirstError();
      } else {
        showToast(refusal?.message ?? String(reason), { tone: 'alert' });
      }
    } finally {
      isSaving = false;
    }
  }

  function resetToDefaults() {
    if (!view) return;
    form = formFromSettings(view.defaults);
    errors = {};
    quarantineOk = null;
    showToast('Padrões restaurados. Salve para aplicar.');
  }

  async function chooseTheme(theme: Theme) {
    try {
      settingsView.set(await setTheme(theme));
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    }
  }

  function jump(event: MouseEvent, id: string) {
    event.preventDefault();
    const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
    document.getElementById(`sec-${id}`)?.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth' });
  }

  const fieldProps = (id: FieldId) => ({
    id,
    value: form?.[id] ?? '',
    error: errors[id] ?? null,
    maxlength: MAX_LENGTH[id],
    onInput: (raw: string) => onInput(id, raw),
    onBlur: () => onBlur(id),
  });
</script>

<div class="page-head">
  <div>
    <h1>Como o Aioson OS Monitor age</h1>
    <p class="page-ctx">configurações</p>
    <p data-aioson-id="settings-safety">{settingsSafety($autoCleanOn)}</p>
  </div>
  <a class="btn sm" href="/settings/pressure" data-aioson-id="link-pressure-settings">
    <svg class="i" aria-hidden="true"><use href="#i-pulse" /></svg>Configurações de pressão
  </a>
</div>
{#if view && form}
  <div class="cfg">
    <nav class="cfg-toc" aria-label="Seções">
      {#each SECTIONS as [id, label] (id)}<a href="#sec-{id}" onclick={(event) => jump(event, id)}>{label}</a>{/each}
    </nav>
    <form novalidate data-aioson-id="settings-form" data-state="ready" onsubmit={save}>
      <section class="cfg-sec" id="sec-limites">
        <h2>Limites e leitura</h2>
        <p>Abaixo do aviso, o app analisa em segundo plano e prepara a lista. Abaixo do crítico, manda notificação do Windows.</p>
        <div class="fields">
          <SettingsField {...fieldProps('warningGb')} label="Aviso" unit="GB livres" help="De 1 a 200. Padrão: 15." inputmode="decimal" />
          <SettingsField {...fieldProps('criticalGb')} label="Crítico" unit="GB livres" help="Menor que o aviso. Padrão: 5." inputmode="decimal" />
          <SettingsField {...fieldProps('readIntervalSecs')} label="Ler o espaço a cada" unit="s" help="De 10 a 3600 s. Padrão: 60." inputmode="numeric" />
        </div>
      </section>
      <section class="cfg-sec" id="sec-ia">
        <h2>Revisão por IA</h2>
        <p>A IA recebe só caminho, tamanho, idade e regra de cada candidato. Ela explica e pode rebaixar um item, mas nunca promove para exclusão nem executa nada.</p>
        <div class="radio-cards" role="radiogroup" aria-label="Provedor de IA">
          {#each PROVIDERS as provider (provider.id)}
            {@const isChecked = form.aiProvider === provider.id}
            <button type="button" class="rc" role="radio" aria-checked={isChecked} data-aioson-id="provider-{provider.id}" onclick={() => form && (form.aiProvider = provider.id)}>
              <span class="t">{provider.title}{#if isChecked}<svg class="i" aria-hidden="true"><use href="#i-check" /></svg>{/if}</span>
              <span class="d">{provider.detail}</span>
            </button>
          {/each}
        </div>
        <div class="toggle-row" style="margin-top:16px">
          <div><b style="font-weight:500">Se o provedor falhar, tentar o outro</b><div class="help muted" style="font-size:12px">Claude Code › Codex › só regras</div></div>
          <button class="switch" type="button" role="switch" aria-checked={form.aiFallback} aria-label="Se o provedor falhar, tentar o outro" onclick={() => form && (form.aiFallback = !form.aiFallback)}></button>
        </div>
        <div class="fields" style="margin-top:8px">
          <SettingsField {...fieldProps('aiTimeoutSecs')} label="Desistir da IA após" unit="s" help="De 30 a 600 s. Depois disso, a lista segue só com as regras." inputmode="numeric" />
        </div>
        <div style="margin-top:16px"><span class="cmd-label">chamada que o app faz</span><div class="cmd" style="margin-top:8px" data-aioson-id="provider-call">{call}</div></div>
      </section>
      <ScanScopeSection {view} />
      <ProtectedPathsSection {view} />
      <section class="cfg-sec" id="sec-quarentena">
        <h2>Quarentena e projetos ativos</h2>
        <p>Para onde vão os itens incertos. Precisa estar fora do C:, senão não libera espaço. Itens de projeto ativo nunca vêm marcados.</p>
        <div class="fields">
          <SettingsField {...fieldProps('quarantineDir')} ok={quarantineOk} loading={quarantineChecking} label="Pasta da quarentena" help="Fora do C:. Padrão: D:\CleanDev\quarantine. Criada ao salvar, se não existir." />
          <SettingsField {...fieldProps('quarantineRetentionDays')} label="Manter por" unit="dias" help="De 1 a 90. Padrão: 7. Vale para os lotes novos." inputmode="numeric" />
          <SettingsField {...fieldProps('activeProjectDays')} label="Projeto ativo se mexido há menos de" unit="dias" help="De 1 a 90. Padrão: 14." inputmode="numeric" />
        </div>
      </section>
      <section class="cfg-sec" id="sec-app">
        <h2>App</h2>
        <div class="toggle-row">
          <div><b style="font-weight:500">Iniciar com o Windows</b><div class="muted" style="font-size:12px">Minimizado na bandeja</div></div>
          <button class="switch" type="button" role="switch" aria-checked={form.startWithWindows} aria-label="Iniciar com o Windows" onclick={() => form && (form.startWithWindows = !form.startWithWindows)}></button>
        </div>
        <div class="toggle-row">
          <div><b style="font-weight:500">Tema</b><div class="muted" style="font-size:12px">Tinta (escuro) ou porcelana (claro)</div></div>
          <div class="seg">
            <button type="button" aria-pressed={view.settings.theme === 'dark'} onclick={() => chooseTheme('dark')}><svg class="i" aria-hidden="true"><use href="#i-moon" /></svg>Tinta</button>
            <button type="button" aria-pressed={view.settings.theme === 'light'} onclick={() => chooseTheme('light')}><svg class="i" aria-hidden="true"><use href="#i-sun" /></svg>Porcelana</button>
          </div>
        </div>
        <p class="mono muted" style="font-size:12px;margin:8px 0 0">arquivo: {view.dataDir}\settings.json</p>
      </section>
      <div class="save-bar">
        <button type="submit" class="btn solid-zinco" data-aioson-id="action-save-settings" disabled={isSaving}>Salvar configurações</button>
        <button type="button" class="btn ghost" onclick={resetToDefaults}>Voltar aos padrões</button>
        <span class="mono muted" data-aioson-id="save-note">{savedNote}</span>
      </div>
    </form>
  </div>
{:else}
  <section class="panel empty-state" data-state="loading" aria-busy="true">
    <span class="skel" style="width: 220px"></span>
  </section>
{/if}
