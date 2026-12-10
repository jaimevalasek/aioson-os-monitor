<script lang="ts">
  // Tela Docker (CAP-docker): o docker_data.vhdx achado pelo local configurado, o uso real dentro
  // dele, o contexto e as distros WSL (AC-38); as quatro etapas com os modais da AC-39 a AC-42
  // (AC-56) e o guia de mudança para o D: (AC-43). Nada roda sem o modal confirmado (RULE-01).
  import { onMount } from 'svelte';
  import { compactDockerDisk, onDockerUpdated, openDockerDesktop, pruneDocker, startDocker, stopDocker, type DockerStatus, type DockerTask, type PruneOptionId } from '$lib/api';
  import ConfirmModal from '$lib/components/ConfirmModal.svelte';
  import DockerSteps from '$lib/components/DockerSteps.svelte';
  import {
    compactConsequence,
    compactTitle,
    compactionGain,
    defaultSelection,
    dockerStage,
    dockerStatus,
    effectiveStage,
    forgetStatusFromOtherLanguage,
    hasPairWarning,
    initialStage,
    isContainerListKnown,
    pruneConsequence,
    pruneTitle,
    refreshDockerStatus,
    restartChoice,
    selectionBytes,
    stopConsequence,
    stopLabel,
    stopTitle,
    textSlots,
    type DockerStage,
  } from '$lib/docker';
  import { formatBytes, formatClock } from '$lib/format';
  import { t } from '$lib/i18n.svelte';
  import { showToast } from '$lib/toasts';

  let isReading = $state(false);
  let readError = $state<string | null>(null);
  let isSending = $state(false);
  let modal = $state<'prune' | 'stop' | 'compact' | null>(null);
  let selection = $state<Set<PruneOptionId>>(new Set());
  let isPluggedIn = $state(false);

  const status = $derived($dockerStatus);
  const stage = $derived(status && $dockerStage ? effectiveStage($dockerStage, status) : null);
  const disk = $derived(status?.disk ?? null);
  const usageTotal = $derived(
    status?.usage ? status.usage.images.sizeBytes + status.usage.buildCache.sizeBytes + status.usage.containers.sizeBytes + status.usage.volumes.sizeBytes : null,
  );
  const selectedBytes = $derived(status ? selectionBytes(status.pruneOptions, selection) : 0);
  const distrosOnC = $derived(status?.distros.filter((d) => d.isOnC) ?? []);

  async function read(fresh: boolean) {
    isReading = true;
    try {
      const next = await refreshDockerStatus(fresh);
      readError = null;
      if ($dockerStage === null) dockerStage.set(initialStage(next));
    } catch (error) {
      readError = String(error);
    } finally {
      isReading = false;
    }
  }

  onMount(() => {
    forgetStatusFromOtherLanguage();
    read(true);
    // Uma etapa começou ou terminou: a leitura do backend já está fresca.
    const stop = onDockerUpdated(() => read(false));
    return () => {
      stop.then((unlisten) => unlisten());
    };
  });

  /** Mostra o progresso da etapa já no clique, antes da resposta do backend. */
  function markTask(task: DockerTask) {
    dockerStatus.update((current) => (current ? { ...current, task } : current));
  }

  async function send(task: DockerTask, action: () => Promise<DockerStatus>, done: (next: DockerStatus) => void) {
    modal = null;
    isSending = true;
    markTask(task);
    try {
      const next = await action();
      dockerStatus.set(next);
      done(next);
    } catch (error) {
      showToast(String(error), { tone: 'alert' });
      await read(true);
    } finally {
      isSending = false;
    }
  }

  function openPrune() {
    if (!status) return;
    selection = defaultSelection(status.pruneOptions);
    modal = 'prune';
  }

  function toggleOption(id: PruneOptionId) {
    const next = new Set(selection);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selection = next;
  }

  function confirmPrune() {
    const options = [...selection];
    send('pruning', () => pruneDocker(options), (next) => {
      dockerStage.set('stop');
      const freed = next.lastPrune?.freedBytes;
      showToast(freed == null ? t('docker.toast.pruned') : t('docker.toast.freed', { size: formatBytes(freed) }));
    });
  }

  function confirmStop() {
    send('stopping', stopDocker, () => dockerStage.set('compact'));
  }

  function openCompact() {
    isPluggedIn = false;
    modal = 'compact';
  }

  function confirmCompact() {
    send('compacting', () => compactDockerDisk(isPluggedIn), (next) => {
      const result = next.lastCompaction;
      if (result?.status === 'done') {
        dockerStage.set('restart');
        const gain = compactionGain(result);
        showToast(gain === null ? t('docker.toast.compacted') : t('docker.compact.gain', { size: formatBytes(gain) }));
      }
    });
  }

  function startForPrune() {
    send('starting', startDocker, () => showToast(t('docker.toast.started_for_prune')));
  }

  function restart() {
    send('starting', startDocker, () => {
      dockerStage.set('done');
      restartChoice.set('started');
      showToast(t('docker.toast.restarted'));
    });
  }

  function leaveStopped() {
    dockerStage.set('done');
    restartChoice.set('left');
    showToast(t('docker.left_stopped'));
  }

  function goTo(next: DockerStage) {
    dockerStage.set(next);
  }

  function runAgain() {
    if (!status) return;
    restartChoice.set(null);
    dockerStage.set(status.engine === 'running' ? 'prune' : initialStage({ ...status, lastCompaction: null }));
  }

  async function openDesktop() {
    try {
      await openDockerDesktop();
    } catch (error) {
      showToast(String(error), { tone: 'alert' });
    }
  }
</script>

{#snippet coded(text: string, codes: Record<string, string>)}{#each textSlots(text) as part, i (i)}{#if part.slot}<code
        >{codes[part.slot] ?? ''}</code
      >{:else}{part.text}{/if}{/each}{/snippet}

<div class="page-head">
  <div>
    <h1>{t('docker.title')}</h1>
    <p class="page-ctx">
      docker desktop{status?.desktopVersion ? ` ${status.desktopVersion}` : ''} · {status?.context ? t('docker.context', { name: status.context.name }) : 'wsl'}
    </p>
    <p>{t('docker.intro')}</p>
  </div>
  <div class="head-actions">
    {#if status}<span class="mono muted">{t('docker.read_at', { time: formatClock(status.readAtMs) })}</span>{/if}
    <button class="btn ghost sm" type="button" disabled={isReading || isSending || status?.task != null} onclick={() => read(true)} data-aioson-id="docker-read-again"
      >{isReading ? t('docker.reading') : t('docker.read_again')}</button
    >
  </div>
</div>

{#if !status}
  <section class="panel" data-state={readError ? 'error' : 'loading'} aria-busy={!readError} data-aioson-id="docker-loading">
    {#if readError}
      <p role="alert">{t('docker.read_error', { error: readError })}</p>
    {:else}
      <div class="progress"><span style="width: 40%"></span></div>
      <p class="mono muted" style="margin-top: 8px">{t('docker.loading')}</p>
    {/if}
  </section>
{:else}
  {#if status.engineNote && status.engine !== 'stopped'}
    <div class="banner warn" role="status" style="margin-bottom: 16px" data-aioson-id="docker-engine-note" data-state="error">
      <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
      <div class="b-body"><p>{status.engineNote}</p></div>
    </div>
  {:else if status.engineNote}
    <div class="banner" style="margin-bottom: 16px" data-aioson-id="docker-engine-note">
      <svg class="i lg" aria-hidden="true"><use href="#i-info" /></svg>
      <div class="b-body"><p>{status.engineNote}</p></div>
    </div>
  {/if}

  <div class="home-grid">
    {#if disk && stage}
      <section class="panel span-8" data-aioson-id="docker-flow" data-aioson-tour="docker-flow" data-state="ready">
        <div class="vhdx" style="margin-bottom: 8px">
          <div class="cell" data-aioson-id="docker-disk">
            <span class="eyebrow">{t('docker.size_on', { drive: disk.isOnC ? 'C:' : disk.path.slice(0, 2) })}</span>
            <b>{disk.sizeBytes !== null ? formatBytes(disk.sizeBytes) : '—'}</b>
            <span class="mono muted">{disk.path}</span>
            <span class="muted source">{t(`docker.source.${disk.source}`)}</span>
          </div>
          <div class="cell" data-aioson-id="docker-usage">
            <span class="eyebrow">{t('docker.real_usage')}</span>
            <b>{usageTotal !== null ? formatBytes(usageTotal) : '—'}</b>
            {#if status.usage}
              <span class="mono muted">
                {t('docker.usage_detail', {
                  images: formatBytes(status.usage.images.sizeBytes),
                  build_cache: formatBytes(status.usage.buildCache.sizeBytes),
                  volumes: formatBytes(status.usage.volumes.sizeBytes),
                  containers: formatBytes(status.usage.containers.sizeBytes),
                })}
              </span>
            {:else}
              <span class="mono muted">{t('docker.usage_needs_engine')}</span>
            {/if}
          </div>
        </div>
        <DockerSteps
          {status}
          {stage}
          restartChoice={$restartChoice}
          {isSending}
          onPrune={openPrune}
          onSkipPrune={() => goTo('stop')}
          onStartForPrune={startForPrune}
          onStop={() => (modal = 'stop')}
          onCompact={openCompact}
          onSkipCompact={() => goTo('restart')}
          onRestart={restart}
          onLeave={leaveStopped}
        />
        {#if stage === 'done'}
          <button class="btn ghost sm" type="button" onclick={runAgain} data-aioson-id="docker-run-again">{t('docker.run_again')}</button>
        {/if}
      </section>
    {:else}
      <section class="panel span-8 empty-state" data-state="empty" data-aioson-id="docker-empty">
        <h2 class="voice-human">{status.engine === 'notInstalled' ? t('docker.empty.no_desktop_title') : t('docker.empty.not_found_title')}</h2>
        <p>
          {status.engine === 'notInstalled' ? t('docker.empty.no_desktop_body') : t('docker.empty.not_found_body')}
        </p>
      </section>
    {/if}

    <div class="span-4 side-col">
      <section class="panel" data-aioson-id="docker-move-guide">
        <h2 class="side-title">{t('docker.guide.title')}</h2>
        {#if disk && !disk.isOnC}
          <div class="banner ok" data-state="success" data-aioson-id="docker-disk-moved">
            <svg class="i lg" aria-hidden="true"><use href="#i-check" /></svg>
            <div class="b-body">
              <b>{t('docker.guide.moved')}</b>
              <p class="mono">{disk.path}</p>
            </div>
          </div>
        {:else}
          <p class="soft" style="margin: 0">
            {t('docker.guide.gain_today', { size: disk?.sizeBytes != null ? formatBytes(disk.sizeBytes) : '—' })}
          </p>
          {#if status.moveNeedsUpdate}
            <div class="banner warn" style="margin-top: 12px" data-aioson-id="docker-update-first">
              <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
              <div class="b-body">
                <b>{t('docker.guide.update_title')}</b>
                <p>
                  {t('docker.guide.update_body', { version: status.desktopVersion ?? '' })}
                </p>
              </div>
            </div>
          {/if}
          <ol class="guide-steps">
            {#if status.moveNeedsUpdate}<li>{t('docker.guide.step_update')}</li>{/if}
            <li>{t('docker.guide.step_clean')}</li>
            <li>{t('docker.guide.step_backup')}</li>
            <li>{@render coded(t('docker.guide.step_open'), { path: 'Settings › Resources › Advanced' })}</li>
            <li>{@render coded(t('docker.guide.step_location'), { field: 'Disk image location', folder: 'D:\\Docker' })}</li>
            <li>{t('docker.guide.step_apply')}</li>
          </ol>
          <button class="btn zinco sm" type="button" disabled={status.task != null} onclick={openDesktop} data-aioson-id="docker-open-desktop"
            >{t('docker.guide.open_desktop')}</button
          >
        {/if}
      </section>

      <section class="panel" data-aioson-id="docker-wsl-distros">
        <h2 class="side-title">{t('docker.wsl.title')}</h2>
        {#if distrosOnC.length > 0}
          <p class="soft" style="margin: 0 0 8px">{t('docker.wsl.on_c', { count: distrosOnC.length })}</p>
        {/if}
        {#if status.distros.length === 0}
          <p class="soft" style="margin: 0">{t('docker.wsl.none')}</p>
        {:else}
          <ul class="distro-list">
            {#each status.distros as distro (distro.name)}
              <li data-aioson-id="distro-{distro.name}">
                <div class="d-head">
                  <b>{distro.name}</b>
                  {#if distro.isOnC}<span class="chip warn">{t('docker.wsl.on_c_chip')}</span>{/if}
                  {#if distro.isRunning}<span class="chip ok"><span class="dot"></span>{t('docker.wsl.running')}</span>{/if}
                  <span class="mono muted size">{distro.sizeBytes !== null ? formatBytes(distro.sizeBytes) : ''}</span>
                </div>
                <span class="mono muted d-path">{distro.vhdPath}</span>
                {#if distro.isOnC && distro.isDocker}
                  <p class="hint">{t('docker.wsl.follows_docker')}</p>
                {:else if distro.moveHint}
                  <p class="hint">{@render coded(t('docker.wsl.move'), { command: distro.moveHint })}</p>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    </div>
  </div>
{/if}

{#if status && modal === 'prune'}
  <ConfirmModal
    title={pruneTitle(selectedBytes)}
    consequence={pruneConsequence()}
    confirmLabel={t('docker.prune.confirm', { size: formatBytes(selectedBytes) })}
    tone="solid-zinco"
    isConfirmDisabled={selection.size === 0}
    dataId="docker-prune-modal"
    onConfirm={confirmPrune}
    onCancel={() => (modal = null)}
  >
    <div class="opt-list">
      {#each status.pruneOptions as option (option.id)}
        <div class="opt" data-aioson-id="prune-option-{option.id}">
          <button class="cb" type="button" role="checkbox" aria-checked={selection.has(option.id)} aria-label={option.label} onclick={() => toggleOption(option.id)}>
            {#if selection.has(option.id)}<svg class="i" aria-hidden="true"><use href="#i-check" /></svg>{/if}
          </button>
          <div>
            <div class="lbl">{option.label}</div>
            <div class="hint">{option.hint}</div>
            {#if option.warning}<div class="hint warn-text">{option.warning}</div>{/if}
            <div class="hint mono">{option.command}</div>
          </div>
          <span class="mono">{formatBytes(option.estimatedBytes)}</span>
        </div>
      {/each}
    </div>
    {#if hasPairWarning(selection)}
      <div class="banner warn" role="alert" data-aioson-id="docker-pair-warning">
        <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
        <div class="b-body"><p>{status.pairWarning}</p></div>
      </div>
    {/if}
  </ConfirmModal>
{/if}

{#if status && modal === 'stop'}
  <ConfirmModal
    title={stopTitle()}
    consequence={stopConsequence(status.runningContainers, status.runningDistros, isContainerListKnown(status.engine))}
    confirmLabel={stopLabel(status.runningContainers)}
    tone="solid-zinco"
    dataId="docker-stop-modal"
    onConfirm={confirmStop}
    onCancel={() => (modal = null)}
  >
    {#if status.runningContainers.length > 0}
      <ul class="m-list" aria-label={t('docker.running_containers_aria')}>
        {#each status.runningContainers as name (name)}<li>{name}</li>{/each}
      </ul>
    {/if}
  </ConfirmModal>
{/if}

{#if status && modal === 'compact'}
  <ConfirmModal
    title={compactTitle()}
    consequence={compactConsequence()}
    confirmLabel={t('docker.compact.confirm')}
    tone="solid-zinco"
    isConfirmDisabled={!isPluggedIn}
    dataId="docker-compact-modal"
    onConfirm={confirmCompact}
    onCancel={() => (modal = null)}
  >
    <ul class="guide-steps">
      <li>{t('docker.compact.backup')}</li>
      <li>{t('docker.compact.dont_open')}</li>
      <li>
        {#if disk?.sizeBytes != null}{@render coded(t('docker.compact.size_at', { size: formatBytes(disk.sizeBytes) }), { path: disk.path })}{:else}<code
            >{disk?.path}</code
          >{/if}
      </li>
    </ul>
    <div class="opt plugged">
      <button class="cb" type="button" role="checkbox" aria-checked={isPluggedIn} aria-labelledby="plugged-label" onclick={() => (isPluggedIn = !isPluggedIn)} data-aioson-id="docker-plugged-in">
        {#if isPluggedIn}<svg class="i" aria-hidden="true"><use href="#i-check" /></svg>{/if}
      </button>
      <div class="lbl" id="plugged-label">{t('docker.compact.plugged_in')}</div>
    </div>
  </ConfirmModal>
{/if}

<style>
  .head-actions {
    display: flex;
    align-items: center;
    gap: var(--s-3);
  }
  .source {
    display: block;
    font-size: var(--t-12);
    margin-top: 2px;
  }
  .side-col {
    display: grid;
    gap: var(--s-4);
    align-content: start;
  }
  .side-title {
    margin: 0 0 8px;
    font-size: var(--t-16);
  }
  .distro-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: var(--s-3);
  }
  .distro-list li {
    display: grid;
    gap: 4px;
    min-width: 0;
  }
  .d-head {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    flex-wrap: wrap;
  }
  .d-head .size {
    margin-left: auto;
  }
  .d-path {
    word-break: break-all;
    font-size: var(--t-12);
  }
  .hint {
    margin: 0;
    font-size: var(--t-12);
    color: var(--fumaca);
  }
  .hint code {
    font: 500 var(--t-12) / 1.4 var(--f-mono);
    color: var(--marfim);
    word-break: break-all;
  }
  .warn-text {
    color: var(--cobre-ink);
  }
  .plugged {
    grid-template-columns: 22px minmax(0, 1fr);
    margin-top: var(--s-3);
  }
</style>
