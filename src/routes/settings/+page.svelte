<script lang="ts">
  // Configurações (AC-44, AC-45, AC-46): campos com máscara e validação ao sair do campo e ao
  // salvar; "Salvar configurações" grava em %APPDATA% e aplica sem reiniciar; raízes, caminhos
  // protegidos, tema e idioma gravam na hora (o idioma troca todas as janelas, AC-app-i18n-04). A regra de segurança nomeia a exceção da limpeza automática
  // do regenerável quando ela está ligada (AC-PG-54).
  import { onMount, tick } from 'svelte';
  import {
    checkQuarantineDir,
    getAiCalls,
    getSettings,
    saveSettings,
    setLanguage,
    setTheme,
    type AiCalls,
    type SaveSettingsError,
    type Theme,
  } from '$lib/api';
  import { settingsView } from '$lib/app-state';
  import { autoCleanOn, settingsSafety } from '$lib/auto-clean';
  import ProtectedPathsSection from '$lib/components/ProtectedPathsSection.svelte';
  import ScanScopeSection from '$lib/components/ScanScopeSection.svelte';
  import SettingsField from '$lib/components/SettingsField.svelte';
  import { bytesToGb, formatClock, formatGbNumber } from '$lib/format';
  import { t } from '$lib/i18n.svelte';
  import {
    FORM_FIELDS,
    MAX_LENGTH,
    draftFromForm,
    formFromSettings,
    maskField,
    relocalizeForm,
    validateField,
    validateForm,
    type FieldErrors,
    type FieldId,
    type SettingsForm,
  } from '$lib/settings-validation';
  import { showToast } from '$lib/toasts';

  const PROVIDERS = $derived([
    { id: 'claude', title: 'Claude Code', detail: t('settings.ai.claude_detail') },
    { id: 'codex', title: 'Codex', detail: t('settings.ai.codex_detail') },
    { id: 'none', title: t('settings.ai.none_title'), detail: t('settings.ai.none_detail') },
  ] as const);
  const SECTIONS = $derived([
    ['limites', t('settings.toc.limits')],
    ['ia', t('settings.toc.ai')],
    ['escopo', t('settings.toc.scope')],
    ['protecao', t('settings.toc.protected')],
    ['quarentena', t('settings.toc.quarantine')],
    ['app', t('settings.toc.app')],
  ] as const);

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
    quarantineChecking = t('settings.quarantine.checking', { drive });
    try {
      const free = await checkQuarantineDir(path);
      if (form?.quarantineDir === path) quarantineOk = t('settings.quarantine.ok', { gb: formatGbNumber(bytesToGb(free)), drive });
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
      savedNote = t('settings.saved_note', { time: formatClock(Date.now()) });
      showToast(t('settings.saved_toast'));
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
    showToast(t('settings.reset_toast'));
  }

  async function chooseTheme(theme: Theme) {
    try {
      settingsView.set(await setTheme(theme));
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    }
  }

  // Grava e troca na hora; se gravar falhar, o controle continua no idioma anterior (vem do backend)
  // e o erro aparece no idioma em uso (AC-app-i18n-04).
  async function chooseLanguage(language: string) {
    if (language === view?.language) return;
    try {
      settingsView.set(await setLanguage(language));
      // O idioma já valeu (o `settingsView` o aplica): os campos de GB mostram o decimal novo.
      if (form) form = relocalizeForm(form);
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
    <h1>{t('settings.heading')}</h1>
    <p class="page-ctx">{t('settings.context')}</p>
    <p data-aioson-id="settings-safety">{settingsSafety($autoCleanOn)}</p>
  </div>
  <a class="btn sm" href="/settings/pressure" data-aioson-id="link-pressure-settings">
    <svg class="i" aria-hidden="true"><use href="#i-pulse" /></svg>{t('settings.link_pressure')}
  </a>
</div>
{#if view && form}
  <div class="cfg">
    <nav class="cfg-toc" aria-label={t('settings.toc_aria')}>
      {#each SECTIONS as [id, label] (id)}<a href="#sec-{id}" onclick={(event) => jump(event, id)}>{label}</a>{/each}
    </nav>
    <form novalidate data-aioson-id="settings-form" data-state="ready" onsubmit={save}>
      <section class="cfg-sec" id="sec-limites">
        <h2>{t('settings.limits.heading')}</h2>
        <p>{t('settings.limits.intro')}</p>
        <div class="fields">
          <SettingsField {...fieldProps('warningGb')} label={t('settings.field.warning')} unit={t('settings.unit.gb_free')} help={t('settings.field.warning_help')} inputmode="decimal" />
          <SettingsField {...fieldProps('criticalGb')} label={t('settings.field.critical')} unit={t('settings.unit.gb_free')} help={t('settings.field.critical_help')} inputmode="decimal" />
          <SettingsField {...fieldProps('readIntervalSecs')} label={t('settings.field.interval')} unit="s" help={t('settings.field.interval_help')} inputmode="numeric" />
        </div>
      </section>
      <section class="cfg-sec" id="sec-ia">
        <h2>{t('settings.ai.heading')}</h2>
        <p>{t('settings.ai.intro')}</p>
        <div class="radio-cards" role="radiogroup" aria-label={t('settings.ai.provider_aria')}>
          {#each PROVIDERS as provider (provider.id)}
            {@const isChecked = form.aiProvider === provider.id}
            <button type="button" class="rc" role="radio" aria-checked={isChecked} data-aioson-id="provider-{provider.id}" onclick={() => form && (form.aiProvider = provider.id)}>
              <span class="t">{provider.title}{#if isChecked}<svg class="i" aria-hidden="true"><use href="#i-check" /></svg>{/if}</span>
              <span class="d">{provider.detail}</span>
            </button>
          {/each}
        </div>
        <div class="toggle-row" style="margin-top:16px">
          <div><b style="font-weight:500">{t('settings.ai.fallback')}</b><div class="help muted" style="font-size:12px">{t('settings.ai.fallback_chain')}</div></div>
          <button class="switch" type="button" role="switch" aria-checked={form.aiFallback} aria-label={t('settings.ai.fallback')} onclick={() => form && (form.aiFallback = !form.aiFallback)}></button>
        </div>
        <div class="fields" style="margin-top:8px">
          <SettingsField {...fieldProps('aiTimeoutSecs')} label={t('settings.field.ai_timeout')} unit="s" help={t('settings.field.ai_timeout_help')} inputmode="numeric" />
        </div>
        <div style="margin-top:16px"><span class="cmd-label">{t('settings.ai.call_label')}</span><div class="cmd" style="margin-top:8px" data-aioson-id="provider-call">{call}</div></div>
      </section>
      <ScanScopeSection {view} />
      <ProtectedPathsSection {view} />
      <section class="cfg-sec" id="sec-quarentena">
        <h2>{t('settings.quarantine.heading')}</h2>
        <p>{t('settings.quarantine.intro')}</p>
        <div class="fields">
          <SettingsField {...fieldProps('quarantineDir')} ok={quarantineOk} loading={quarantineChecking} label={t('settings.field.quarantine_dir')} help={t('settings.field.quarantine_dir_help')} />
          <SettingsField {...fieldProps('quarantineRetentionDays')} label={t('settings.field.retention')} unit={t('settings.unit.days')} help={t('settings.field.retention_help')} inputmode="numeric" />
          <SettingsField {...fieldProps('activeProjectDays')} label={t('settings.field.active_project')} unit={t('settings.unit.days')} help={t('settings.field.active_project_help')} inputmode="numeric" />
        </div>
      </section>
      <section class="cfg-sec" id="sec-app">
        <h2>{t('settings.app.heading')}</h2>
        <div class="toggle-row">
          <div><b style="font-weight:500">{t('settings.app.start_with_windows')}</b><div class="muted" style="font-size:12px">{t('settings.app.start_minimized')}</div></div>
          <button class="switch" type="button" role="switch" aria-checked={form.startWithWindows} aria-label={t('settings.app.start_with_windows')} onclick={() => form && (form.startWithWindows = !form.startWithWindows)}></button>
        </div>
        <div class="toggle-row">
          <div><b style="font-weight:500">{t('settings.app.theme')}</b><div class="muted" style="font-size:12px">{t('settings.app.theme_help')}</div></div>
          <div class="seg">
            <button type="button" aria-pressed={view.settings.theme === 'dark'} onclick={() => chooseTheme('dark')}><svg class="i" aria-hidden="true"><use href="#i-moon" /></svg>{t('settings.app.theme_dark')}</button>
            <button type="button" aria-pressed={view.settings.theme === 'light'} onclick={() => chooseTheme('light')}><svg class="i" aria-hidden="true"><use href="#i-sun" /></svg>{t('settings.app.theme_light')}</button>
          </div>
        </div>
        <div class="toggle-row" data-aioson-id="settings-language">
          <div><b style="font-weight:500" id="language-label">{t('settings.app.language')}</b><div class="muted" style="font-size:12px">{t('settings.app.language_help')}</div></div>
          <div class="seg" role="group" aria-labelledby="language-label">
            {#each view.languages ?? [] as language (language.tag)}
              <button type="button" lang={language.tag} aria-pressed={view.language === language.tag} data-language={language.tag} onclick={() => chooseLanguage(language.tag)}>{language.name}</button>
            {/each}
          </div>
        </div>
        <p class="mono muted" style="font-size:12px;margin:8px 0 0">{t('settings.app.file', { path: `${view.dataDir}\\settings.json` })}</p>
      </section>
      <div class="save-bar">
        <button type="submit" class="btn solid-zinco" data-aioson-id="action-save-settings" disabled={isSaving}>{t('settings.save')}</button>
        <button type="button" class="btn ghost" onclick={resetToDefaults}>{t('settings.reset')}</button>
        <span class="mono muted" data-aioson-id="save-note">{savedNote}</span>
      </div>
    </form>
  </div>
{:else}
  <section class="panel empty-state" data-state="loading" aria-busy="true">
    <span class="skel" style="width: 220px"></span>
  </section>
{/if}
