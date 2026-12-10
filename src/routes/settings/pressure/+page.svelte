<script lang="ts">
  // Configurações de pressão (AC-PG-50, AC-PG-51, AC-PG-52; desvio 1 do PRD: seção própria, aberta
  // de Configurações e da Saúde). Os limiares só aceitam dígitos, validam ao sair do campo e ao
  // salvar com o erro ao lado e `aria-invalid`, e valem depois de "Salvar". O freio preventivo vale
  // na hora. "Aviso às sessões dos agentes" instala e remove o hook das CLIs (AC-PG-26). A IA
  // conselheira vale na hora e mostra a ordem dos provedores das Configurações. A limpeza automática
  // do regenerável vale na hora; desligada, nada sai sem a confirmação do lote (AC-PG-47).
  import { onMount, tick } from 'svelte';
  import NeverTouchSection from '$lib/components/NeverTouchSection.svelte';
  import SessionNoticeSection from '$lib/components/SessionNoticeSection.svelte';
  import SettingsField from '$lib/components/SettingsField.svelte';
  import { diskStatus } from '$lib/app-state';
  import { autoCleanHelp } from '$lib/auto-clean';
  import { formatClock } from '$lib/format';
  import { t } from '$lib/i18n.svelte';
  import {
    PRESSURE_MAX_LENGTH,
    getPressureSettings,
    maskPressureField,
    pressureDraftFrom,
    pressureFormFrom,
    savePressureSettings,
    setAiAdvisor,
    setAutoClean,
    setPreventiveBrake,
    validatePressureField,
    validatePressureForm,
    type PressureFieldErrors,
    type PressureFieldId,
    type PressureForm,
    type PressureSaveError,
    type PressureSettingsView,
  } from '$lib/pressure-settings';
  import { showToast } from '$lib/toasts';

  let view = $state<PressureSettingsView | null>(null);
  let form = $state<PressureForm | null>(null);
  let errors = $state<PressureFieldErrors>({});
  let isSaving = $state(false);
  let isSwitching = $state(false);
  let savedAtMs = $state<number | null>(null);
  const hasErrors = $derived(Object.keys(errors).length > 0);

  onMount(() => {
    getPressureSettings().then((loaded) => {
      view = loaded;
      form = pressureFormFrom(loaded.config);
    });
  });

  function setError(id: PressureFieldId, message: string | null) {
    const { [id]: _, ...rest } = errors;
    errors = message ? { ...rest, [id]: message } : rest;
  }

  function onInput(id: PressureFieldId, raw: string): string {
    const masked = maskPressureField(id, raw);
    if (!form) return masked;
    form[id] = masked;
    if (errors[id] && !validatePressureField(id, form)) setError(id, null);
    return masked;
  }

  function onBlur(id: PressureFieldId) {
    if (!form) return;
    setError(id, validatePressureField(id, form));
    // A ordem atenção < crítico < emergência: mudar um revalida os vizinhos que já têm texto.
    if (id === 'criticalPct') {
      for (const other of ['attentionPct', 'emergencyPct'] as const) {
        if (form[other]) setError(other, validatePressureField(other, form));
      }
    }
  }

  async function focusFirstError() {
    await tick();
    document.querySelector<HTMLInputElement>('[data-aioson-id="pressure-settings"] .input.is-error input')?.focus();
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!form) return;
    errors = validatePressureForm(form);
    if (hasErrors) return focusFirstError();
    isSaving = true;
    try {
      view = await savePressureSettings(pressureDraftFrom(form));
      form = pressureFormFrom(view.config);
      savedAtMs = Date.now();
      showToast(t('settings.saved_toast'));
    } catch (reason) {
      const refusal = reason as PressureSaveError;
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
    form = pressureFormFrom(view.defaults);
    errors = {};
    showToast(t('pressure_settings.toast.defaults_restored'));
  }

  async function togglePreventive() {
    if (!view) return;
    const next = !view.config.preventiveBrake;
    isSwitching = true;
    try {
      view = await setPreventiveBrake(next);
      showToast(t(next ? 'pressure_settings.toast.preventive_on' : 'pressure_settings.toast.preventive_off'));
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    } finally {
      isSwitching = false;
    }
  }

  async function toggleAiAdvisor() {
    if (!view) return;
    const next = !view.config.aiAdvisor;
    isSwitching = true;
    try {
      view = await setAiAdvisor(next);
      showToast(t(next ? 'pressure_settings.toast.advisor_on' : 'pressure_settings.toast.advisor_off'));
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    } finally {
      isSwitching = false;
    }
  }

  async function toggleAutoClean() {
    if (!view) return;
    const next = !view.config.autoClean;
    isSwitching = true;
    try {
      view = await setAutoClean(next);
      showToast(t(next ? 'pressure_settings.toast.auto_clean_on' : 'pressure_settings.toast.auto_clean_off'));
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    } finally {
      isSwitching = false;
    }
  }

  const fieldProps = (id: PressureFieldId) => ({
    id,
    value: form?.[id] ?? '',
    error: errors[id] ?? null,
    maxlength: PRESSURE_MAX_LENGTH[id],
    inputmode: 'numeric' as const,
    onInput: (raw: string) => onInput(id, raw),
    onBlur: () => onBlur(id),
  });
</script>

<div class="page-head">
  <div>
    <h1>{t('pressure_settings.title')}</h1>
    <p class="page-ctx">{t('pressure_settings.context')}</p>
  </div>
  <a class="btn ghost sm" href="/settings">{t('pressure_settings.back')}</a>
</div>

{#if view && form}
  {#if view.warning}
    <div class="banner warn" role="status" style="max-width: 860px; margin-bottom: var(--s-4)">
      <svg class="i" aria-hidden="true"><use href="#i-alert" /></svg>
      <div class="b-body"><p>{view.warning}</p></div>
    </div>
  {/if}
  <form novalidate data-aioson-id="pressure-settings" data-state={hasErrors ? 'error' : 'ready'} style="max-width: 860px" onsubmit={save}>
    <section class="cfg-sec" id="sec-limiares">
      <h2>{t('pressure_settings.thresholds.title')}</h2>
      <p>{t('pressure_settings.thresholds.body')}</p>
      <div class="thr-grid">
        <SettingsField
          {...fieldProps('attentionPct')}
          label={t('pressure_settings.attention.label')}
          unit="%"
          help={t('pressure_settings.attention.help')}
        />
        <SettingsField {...fieldProps('criticalPct')} label={t('pressure_settings.critical.label')} unit="%" help={t('pressure_settings.critical.help')} />
        <SettingsField
          {...fieldProps('emergencyPct')}
          label={t('pressure_settings.emergency.label')}
          unit="%"
          help={t('pressure_settings.emergency.help')}
        />
      </div>
    </section>
    <section class="cfg-sec" id="sec-cpu">
      <h2>CPU</h2>
      <p>{t('pressure_settings.cpu.body')}</p>
      <div class="thr-grid">
        <SettingsField
          {...fieldProps('cpuSaturatedPct')}
          label={t('pressure_settings.cpu_saturated.label')}
          unit="%"
          help={t('pressure_settings.cpu_saturated.help')}
        />
        <SettingsField
          {...fieldProps('cpuWindowSecs')}
          label={t('pressure_settings.cpu_window.label')}
          unit="s"
          help={t('pressure_settings.cpu_window.help')}
        />
        <SettingsField
          {...fieldProps('pauseMaxMins')}
          label={t('pressure_settings.pause_max.label')}
          unit="min"
          help={t('pressure_settings.pause_max.help')}
        />
      </div>
    </section>
    <section class="cfg-sec" id="sec-automatico">
      <h2>{t('pressure_settings.auto.title')}</h2>
      <p>{t('pressure_settings.auto.body')}</p>
      <div class="toggle-row">
        <div>
          <b>{t('pressure_settings.preventive.label')}</b>
          <div class="help">{t('pressure_settings.preventive.help')}</div>
        </div>
        <button
          class="switch"
          type="button"
          role="switch"
          aria-checked={view.config.preventiveBrake}
          aria-label={t('pressure_settings.preventive.label')}
          disabled={isSwitching}
          onclick={togglePreventive}
        ></button>
      </div>
      <div class="toggle-row">
        <div>
          <b>{t('pressure_settings.auto_clean.label')}</b>
          <div class="help" data-aioson-id="auto-clean-help">{autoCleanHelp($diskStatus?.warningGb ?? null)}</div>
        </div>
        <button
          class="switch"
          type="button"
          role="switch"
          aria-checked={view.config.autoClean}
          aria-label={t('pressure_settings.auto_clean.label')}
          disabled={isSwitching}
          onclick={toggleAutoClean}
        ></button>
      </div>
      <div class="toggle-row">
        <div>
          <b>{t('pressure_settings.advisor.label')}</b>
          <div class="help" data-aioson-id="ai-advisor-help">
            {t('pressure_settings.advisor.help', { chain: view.aiChain, pct: view.config.emergencyPct })}
          </div>
        </div>
        <button
          class="switch"
          type="button"
          role="switch"
          aria-checked={view.config.aiAdvisor}
          aria-label={t('pressure_settings.advisor.label')}
          disabled={isSwitching}
          onclick={toggleAiAdvisor}
        ></button>
      </div>
    </section>
    <NeverTouchSection {view} onChange={(next) => (view = next)} />
    <SessionNoticeSection />
    <div class="save-bar">
      <button type="submit" class="btn solid-zinco" data-aioson-id="action-save-pressure" disabled={isSaving}>{t('pressure_settings.save')}</button>
      <button type="button" class="btn ghost" onclick={resetToDefaults}>{t('pressure_settings.restore_defaults')}</button>
      <span class="mono muted" data-aioson-id="pressure-save-note" role="status">
        {hasErrors
          ? t('settings.error.fix_fields')
          : savedAtMs !== null
            ? t('settings.saved_note', { time: formatClock(savedAtMs) })
            : t('pressure_settings.apply_note')}
      </span>
    </div>
    <p class="mono muted" style="font-size: 12px; margin: 8px 0 0">{t('pressure_settings.file', { path: view.path })}</p>
  </form>
{:else}
  <section class="panel empty-state" data-state="loading" aria-busy="true">
    <span class="skel" style="width: 220px"></span>
  </section>
{/if}
