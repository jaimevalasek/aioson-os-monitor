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
  let savedNote = $state('');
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
      savedNote = `salvo às ${formatClock(Date.now())}`;
      showToast('Configurações salvas.');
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
    showToast('Padrões restaurados. Salve para aplicar.');
  }

  async function togglePreventive() {
    if (!view) return;
    const next = !view.config.preventiveBrake;
    isSwitching = true;
    try {
      view = await setPreventiveBrake(next);
      showToast(next ? 'Freio preventivo ligado.' : 'Freio preventivo desligado.');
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
      showToast(next ? 'IA conselheira ligada.' : 'IA conselheira desligada: só regras.');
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
      showToast(next ? 'Limpeza automática ligada.' : 'Limpeza automática desligada.');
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
    <h1>Configurações de pressão</h1>
    <p class="page-ctx">memória, CPU, ações automáticas e nunca tocar</p>
  </div>
  <a class="btn ghost sm" href="/settings">Voltar a Configurações</a>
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
      <h2>Limiares de memória</h2>
      <p>O app age desde o crítico. Na emergência, encerra o trabalho culpado.</p>
      <div class="thr-grid">
        <SettingsField {...fieldProps('attentionPct')} label="Atenção" unit="%" help="Só observa. De 50 a 99." />
        <SettingsField {...fieldProps('criticalPct')} label="Crítico" unit="%" help="A escada começa a agir." />
        <SettingsField {...fieldProps('emergencyPct')} label="Emergência" unit="%" help="Encerra o culpado." />
      </div>
    </section>
    <section class="cfg-sec" id="sec-cpu">
      <h2>CPU</h2>
      <p>Build pinando a CPU por alguns segundos é normal. O alerta pede tempo contínuo.</p>
      <div class="thr-grid">
        <SettingsField {...fieldProps('cpuSaturatedPct')} label="CPU saturada a partir de" unit="%" help="Uso total da máquina. De 50 a 100." />
        <SettingsField {...fieldProps('cpuWindowSecs')} label="Por pelo menos" unit="s" help="Janela contínua. De 10 a 600 s." />
        <SettingsField {...fieldProps('pauseMaxMins')} label="Pausa no máximo" unit="min" help="Depois disso, retoma sozinho. De 1 a 15." />
      </div>
    </section>
    <section class="cfg-sec" id="sec-automatico">
      <h2>Automático</h2>
      <p>Os interruptores valem na hora.</p>
      <div class="toggle-row">
        <div>
          <b>Freio preventivo</b>
          <div class="help">Compiladores e test runners do Play nascem em prioridade abaixo do normal.</div>
        </div>
        <button
          class="switch"
          type="button"
          role="switch"
          aria-checked={view.config.preventiveBrake}
          aria-label="Freio preventivo"
          disabled={isSwitching}
          onclick={togglePreventive}
        ></button>
      </div>
      <div class="toggle-row">
        <div>
          <b>Limpeza automática do regenerável</b>
          <div class="help" data-aioson-id="auto-clean-help">{autoCleanHelp($diskStatus?.warningGb ?? null)}</div>
        </div>
        <button
          class="switch"
          type="button"
          role="switch"
          aria-checked={view.config.autoClean}
          aria-label="Limpeza automática do regenerável"
          disabled={isSwitching}
          onclick={toggleAutoClean}
        ></button>
      </div>
      <div class="toggle-row">
        <div>
          <b>IA conselheira</b>
          <div class="help" data-aioson-id="ai-advisor-help">
            {view.aiChain}. Uma chamada por episódio, só com a memória abaixo de {view.config.emergencyPct}%.
          </div>
        </div>
        <button
          class="switch"
          type="button"
          role="switch"
          aria-checked={view.config.aiAdvisor}
          aria-label="IA conselheira"
          disabled={isSwitching}
          onclick={toggleAiAdvisor}
        ></button>
      </div>
    </section>
    <NeverTouchSection {view} onChange={(next) => (view = next)} />
    <SessionNoticeSection />
    <div class="save-bar">
      <button type="submit" class="btn solid-zinco" data-aioson-id="action-save-pressure" disabled={isSaving}>Salvar</button>
      <button type="button" class="btn ghost" onclick={resetToDefaults}>Restaurar padrões</button>
      <span class="mono muted" data-aioson-id="pressure-save-note" role="status">
        {hasErrors ? 'Corrija os campos marcados.' : savedNote || 'Os limiares valem depois de Salvar.'}
      </span>
    </div>
    <p class="mono muted" style="font-size: 12px; margin: 8px 0 0">arquivo: {view.path}</p>
  </form>
{:else}
  <section class="panel empty-state" data-state="loading" aria-busy="true">
    <span class="skel" style="width: 220px"></span>
  </section>
{/if}
