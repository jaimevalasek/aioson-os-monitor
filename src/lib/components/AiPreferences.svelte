<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import { getAiCalls, type AiCall, type AiModels, type AiProvider, type ModelProvider } from '$lib/api';
  import { changeModel, createCatalogLoader, MODEL_PROVIDERS, pasteSeconds, type Catalog } from '$lib/ai-models';
  import { t } from '$lib/i18n.svelte';

  let { provider = $bindable(), fallback = $bindable(), models = $bindable(), timeout,
    timeoutError, modelError = $bindable(), modelErrorField, resetCount, children }: {
    provider: AiProvider;
    fallback: boolean;
    models: AiModels;
    timeout: string;
    timeoutError?: string;
    modelError: string;
    modelErrorField: string;
    resetCount: number;
    children: Snippet;
  } = $props();

  const choices = $derived([
    { id: 'claude', title: MODEL_PROVIDERS.claude, detail: 'Anthropic' },
    { id: 'codex', title: MODEL_PROVIDERS.codex, detail: 'OpenAI' },
    { id: 'none', title: t('settings.ai.none_title'), detail: t('settings.ai.none_detail') },
  ] as const);
  let catalogs = $state<Partial<Record<ModelProvider, Catalog>>>({});
  let warnings = $state<Partial<Record<ModelProvider, boolean>>>({});
  let calls = $state<AiCall[] | null>(null);
  let previewFailed = $state(false);
  const loader = createCatalogLoader((key, value) => {
    catalogs[key] = value;
  });
  const enabled = $derived(provider !== 'none');
  const backup = $derived(provider === 'claude' ? 'codex' : 'claude');
  const attempts = $derived(calls?.filter((step) => !step.blocked) ?? []);
  const backupCall = $derived(calls?.find((step) => step.provider === backup));

  $effect(() => {
    if (!enabled) return;
    untrack(loader.refresh);
    return loader.cancel;
  });

  $effect(() => {
    void resetCount;
    warnings = {};
  });

  $effect(() => {
    // Re-evaluate availability after the native catalog changes, without editing the draft.
    void catalogs.claude;
    void catalogs.codex;
    let current = true;
    calls = null;
    previewFailed = false;
    if (provider === 'none') {
      calls = [];
      return;
    }
    getAiCalls(provider, fallback, $state.snapshot(models)).then(
      (value) => { if (current) calls = value; },
      () => { if (current) previewFailed = true; },
    );
    return () => { current = false; };
  });

  function chooseModel(key: ModelProvider, value: string) {
    const model = catalogs[key]?.models.find((entry) => entry.id === value);
    if (value && !model) return;
    const next = changeModel(models[key].effort, model);
    models[key] = next.choice;
    warnings[key] = next.reset;
    modelError = '';
  }

  function chooseEffort(key: ModelProvider, value: string) {
    models[key] = { ...models[key], effort: value || null };
    warnings[key] = false;
    modelError = '';
  }

  function effortName(key: ModelProvider) {
    const { effort, model } = models[key];
    if (model === null) return t(key === 'claude' ? 'settings.ai.low' : 'settings.ai.defaultCli');
    return effort ? t('settings.ai.' + effort) : t('settings.ai.auto');
  }
</script>

{#snippet fields(key: ModelProvider, primary: boolean)}
  {@const result = catalogs[key]}
  {@const name = MODEL_PROVIDERS[key]}
  {@const choice = models[key]}
  {@const model = result?.models.find((item) => item.id === choice.model)}
  {@const levels = model?.efforts ?? []}
  {@const missingModel = choice.model !== null && !model}
  {@const missingEffort = choice.effort !== null && !levels.includes(choice.effort)}
  {@const blocked = calls?.find((step) => step.provider === key)?.blocked === 'missing'}
  {@const hasEffortHelp = !blocked && !missingModel && !missingEffort}
  {@const invalid = modelError && modelErrorField === key + 'Model'}
  {@const loading = !result || result.status === 'loading'}
  <div class="catalog" data-catalog={key} data-state={result?.status ?? 'loading'}>
    <div class="pair">
      <label>
        <span>{t('settings.ai.model')} <small>· {name}</small></span>
        <select id={key + 'Model'} data-aioson-id={primary ? 'choose-model' : 'choose-model-fallback'}
          aria-label={t(primary ? 'settings.ai.primaryModel' : 'settings.ai.backupModel')}
          aria-invalid={!!invalid} aria-describedby={invalid ? 'ai-model-error' : key + 'Status'}
          disabled={loading && choice.model === null} value={choice.model === null ? '' : choice.model || '!'}
          onchange={(event) => chooseModel(key, event.currentTarget.value)}>
          <option value="">{t('settings.ai.standard')}</option>
          {#if missingModel}
            <option value={choice.model || '!'} disabled>{choice.model || t('settings.ai.unavailable')}</option>
          {/if}
          {#each result?.models ?? [] as entry (entry.id)}
            <option value={entry.id}>{entry.name}</option>
          {/each}
        </select>
      </label>
      <label>
        <span>{t('settings.ai.effort')}</span>
        <select id={key + 'Effort'} data-aioson-id={primary ? 'choose-effort' : 'choose-effort-fallback'}
          aria-label={t(primary ? 'settings.ai.primaryEffort' : 'settings.ai.backupEffort')}
          aria-describedby={hasEffortHelp ? key + 'Help ' + key + 'Status' : key + 'Status'} value={choice.effort ?? ''}
          disabled={!levels.length || loading}
          onchange={(event) => chooseEffort(key, event.currentTarget.value)}>
          <option value="">{choice.model === null ? effortName(key) : t(levels.length ? 'settings.ai.auto' : 'settings.ai.manualOff')}</option>
          {#if missingEffort}<option value={choice.effort} disabled>{choice.effort}</option>{/if}
          {#each levels as level}<option value={level}>{t('settings.ai.' + level)}</option>{/each}
        </select>
      </label>
    </div>
    {#if hasEffortHelp}
      <p id={key + 'Help'}>{choice.model === null ? t('settings.ai.' + key + 'Default') : t(levels.length ? 'settings.ai.cost' : 'settings.ai.noLevels')}</p>
    {/if}
    <div role="status" id={key + 'Status'}>
      {#if warnings[key]}<p class="issue">{t('settings.ai.changed')}</p>{/if}
      {#if !result || result.status === 'loading'}
        <p>{t('settings.ai.loading')}</p>
      {:else if result.status !== 'ready'}
        <div class="notice">
          <p class="issue">{t('settings.ai.' + result.status, { provider: name })}</p>
          <button type="button" class="btn sm" onclick={() => loader.load(key)}>{t('settings.ai.retry', { provider: name })}</button>
        </div>
      {/if}
      {#if blocked || (result?.status === 'ready' && (missingModel || missingEffort))}
        <p class="issue">{t('settings.ai.missing')}</p>
      {:else if !loading && missingModel}
        <p>{t('settings.ai.unknown')}</p>
      {/if}
    </div>
  </div>
{/snippet}

<section class="cfg-sec" id="sec-ia">
  <div class="heading">
    <h2>{t('settings.ai.heading')}</h2>
    <button type="button" class="btn sm" data-aioson-id="refresh-models" disabled={!enabled} onclick={loader.refresh}>
      <svg class="i" aria-hidden="true" viewBox="0 0 24 24"><path d="M20 10a8 8 0 1 0-1 7M20 4v6h-6" /></svg>
      {t('settings.ai.refresh')}
    </button>
  </div>
  <p>{t('settings.ai.intro2')}</p>
  {#if modelError}<p class="issue" id="ai-model-error" role="alert" tabindex="-1">{modelError}</p>{/if}
  <div class="layout">
    <div>
      <fieldset data-aioson-id="choose-provider">
        <legend>{t('settings.ai.primary')}</legend>
        <div class="radio-cards">
          {#each choices as option (option.id)}
            <label class="rc" class:selected={provider === option.id} data-aioson-id="provider-{option.id}">
              <span class="t"><input type="radio" name="ai-provider" value={option.id} bind:group={provider} />{option.title}</span>
              <span class="d">{option.detail}</span>
            </label>
          {/each}
        </div>
      </fieldset>
      {#if provider !== 'none'}
        {@render fields(provider, true)}
        <div class="toggle-row" data-aioson-id="configure-fallback">
          <div>
            <b>{t('settings.ai.backup')}</b>
            <p id="backup-help" class:issue={!!backupCall?.blocked} aria-live="polite">
              {#if !fallback}
                {t('settings.ai.backupOff')}
              {:else if !backupCall}
                {t(previewFailed ? 'settings.ai.previewFailed' : 'settings.ai.previewLoading')}
              {:else if backupCall.blocked === 'explicitRequired'}
                {t('settings.ai.explicitRequired', { name: MODEL_PROVIDERS[backup] })}
              {:else}
                {t(backupCall.blocked === 'missing' ? 'settings.ai.backupMissing' : 'settings.ai.backupOn',
                  { primary: MODEL_PROVIDERS[provider], backup: MODEL_PROVIDERS[backup] })}
              {/if}
            </p>
          </div>
          <button class="switch" type="button" role="switch" aria-checked={fallback} aria-label={t('settings.ai.useBackup')}
            aria-describedby="backup-help" onclick={() => (fallback = !fallback)}></button>
        </div>
        {#if fallback}{@render fields(backup, false)}{/if}
        <div class="seconds" onpaste={pasteSeconds}>{@render children()}</div>
      {:else if timeoutError}
        <p role="alert" class="issue">{timeoutError}</p>
      {/if}
    </div>
    <aside data-aioson-id="preview-attempts" aria-labelledby="order-title">
      <h3 id="order-title">{t('settings.ai.order')}</h3>
      {#if enabled && +timeout >= 30 && +timeout <= 600}<p>{t('settings.ai.budget', { seconds: timeout })}</p>{/if}
      <div aria-live="polite">
        {#if previewFailed}
          <p class="issue">{t('settings.ai.previewFailed')}</p>
        {:else if !calls}
          <p>{t('settings.ai.previewLoading')}</p>
        {:else}
          <ol>
            {#each attempts as step, index (step.provider)}
              <li data-attempt={step.provider}>
                <b>{MODEL_PROVIDERS[step.provider]}</b>
                <p>{models[step.provider].model ?? t('settings.ai.standard')} · {effortName(step.provider)}</p>
                <details>
                  <summary>{t('settings.ai.call_label')}</summary>
                  <code data-aioson-id={index ? 'backup-call' : 'provider-call'}>{step.command}</code>
                </details>
              </li>
            {/each}
            <li>
              <b>{t('settings.ai.rules')}</b>
              <p>{t(enabled ? 'settings.ai.rulesInfo' : 'settings.ai.offInfo')}</p>
              {#if !enabled}<code data-aioson-id="provider-call">{t('ai.call.none')}</code>{/if}
            </li>
          </ol>
        {/if}
      </div>
    </aside>
  </div>
  <p class="privacy">{t('settings.ai.intro')}</p>
</section>

<style>
  #sec-ia { container-type: inline-size; }
  .heading, .notice { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 8px; margin-bottom: 8px; }
  .heading h2, h3 { margin: 0; }
  .layout { display: grid; grid-template-columns: minmax(0, 1.8fr) minmax(228px, 1fr); align-items: start; gap: 24px; }
  fieldset { margin: 0; padding: 0; border: 0; min-inline-size: 0; }
  legend, b, h3 { font-size: var(--t-13); font-weight: 600; padding: 0; }
  legend { margin-bottom: 8px; }
  .radio-cards { grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
  .rc { padding: 12px; align-content: start; }
  .rc .t { justify-content: start; gap: 6px; font-size: var(--t-13); }
  .rc input { accent-color: var(--zinco); margin: 0; flex-shrink: 0; }
  .rc.selected { border-color: var(--zinco); background: var(--zinco-wash); }
  .rc:focus-within { outline: 2px solid var(--zinco-ink); outline-offset: 3px; }
  .pair { display: grid; grid-template-columns: 1.2fr 1fr; gap: 12px; }
  .pair label { display: grid; gap: 8px; align-content: end; min-width: 0; font-weight: 500; }
  small { font-size: inherit; color: var(--marfim-2); font-weight: 400; }
  select { width: 100%; min-width: 0; height: 36px; padding: 0 8px; background: var(--superficie); color: var(--marfim); border: 1px solid var(--linha-2); border-radius: var(--r-2); font: 400 var(--t-13) var(--f-sans); }
  select:disabled { color: var(--marfim-2); opacity: 1; }
  select:focus-visible, summary:focus-visible { outline: 2px solid var(--zinco-ink); outline-offset: 2px; }
  .catalog { padding: 16px 0; font-size: var(--t-12); }
  .toggle-row { padding-bottom: 0; }
  .seconds { border-top: 1px solid var(--linha); margin-top: 12px; padding-top: 16px; }
  .seconds :global(.input) { max-width: 124px; }
  p { font-size: var(--t-12); line-height: 1.55; margin: 4px 0 0; color: var(--marfim-2); overflow-wrap: anywhere; }
  .issue { color: var(--cobre-ink); }
  aside { padding: 16px; border: 1px solid var(--linha-2); border-radius: var(--r-3); background: var(--superficie); min-width: 0; }
  ol { list-style: none; padding: 0; margin: 16px 0 0; }
  li { position: relative; padding: 0 0 20px 20px; border-left: 1px solid var(--linha-2); margin-left: 4px; }
  li::before { content: ''; position: absolute; left: -5px; top: 5px; width: 9px; height: 9px; border-radius: 50%; background: var(--zinco); }
  li:last-child { border-color: transparent; padding-bottom: 0; }
  li:last-child::before { background: var(--fumaca); }
  details { margin-top: 8px; }
  summary { cursor: pointer; font-size: var(--t-12); color: var(--zinco-ink); }
  code { display: block; margin-top: 8px; font: 400 var(--t-11)/1.6 var(--f-mono); overflow-wrap: anywhere; }
  #sec-ia .privacy { margin: 20px 0 0; max-width: none; font-size: var(--t-12); }
  @container (max-width: 700px) { .layout { grid-template-columns: minmax(0, 1fr); gap: 16px; } }
  @container (max-width: 420px) { .pair, .radio-cards { grid-template-columns: minmax(0, 1fr); } }
</style>
