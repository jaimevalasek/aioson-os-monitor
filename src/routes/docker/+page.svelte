<script lang="ts">
  // Tela Docker (CAP-docker): o docker_data.vhdx achado pelo local configurado, o uso real dentro
  // dele, o contexto e as distros WSL (AC-38); as quatro etapas com os modais da AC-39 a AC-42
  // (AC-56) e o guia de mudança para o D: (AC-43). Nada roda sem o modal confirmado (RULE-01).
  import { onMount } from 'svelte';
  import { compactDockerDisk, onDockerUpdated, openDockerDesktop, pruneDocker, startDocker, stopDocker, type DockerStatus, type DockerTask, type PruneOptionId } from '$lib/api';
  import ConfirmModal from '$lib/components/ConfirmModal.svelte';
  import DockerSteps from '$lib/components/DockerSteps.svelte';
  import {
    COMPACT_CONSEQUENCE,
    COMPACT_TITLE,
    compactionGain,
    defaultSelection,
    dockerStage,
    dockerStatus,
    effectiveStage,
    hasPairWarning,
    initialStage,
    isContainerListKnown,
    PRUNE_CONSEQUENCE,
    pruneTitle,
    refreshDockerStatus,
    restartChoice,
    selectionBytes,
    STOP_TITLE,
    stopConsequence,
    stopLabel,
    type DockerStage,
  } from '$lib/docker';
  import { formatBytes } from '$lib/format';
  import { showToast } from '$lib/toasts';

  const SOURCE_LABEL = { settings: 'local configurado no Docker Desktop', registry: 'pasta da distro docker-desktop', default: 'local padrão do Docker' };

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
      showToast(freed == null ? 'Prune concluído. Falta compactar.' : `${formatBytes(freed)} liberados dentro do Docker. Falta compactar.`);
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
        showToast(gain === null ? 'Compactação concluída.' : `O C: ganhou ${formatBytes(gain)}.`);
      }
    });
  }

  function startForPrune() {
    send('starting', startDocker, () => showToast('Docker Desktop rodando. O prune já pode ser feito.'));
  }

  function restart() {
    send('starting', startDocker, () => {
      dockerStage.set('done');
      restartChoice.set('started');
      showToast('Docker Desktop rodando de novo.');
    });
  }

  function leaveStopped() {
    dockerStage.set('done');
    restartChoice.set('left');
    showToast('O Docker fica parado. Inicie pelo Docker Desktop quando precisar.');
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

<div class="page-head">
  <div>
    <h1>Disco do Docker</h1>
    <p class="page-ctx">
      docker desktop{status?.desktopVersion ? ` ${status.desktopVersion}` : ''} · {status?.context ? `contexto ${status.context.name}` : 'wsl'}
    </p>
    <p>O disco virtual do Docker cresce e não encolhe sozinho. Limpar por dentro libera espaço só dentro dele; compactar devolve esse espaço ao C:.</p>
  </div>
  <div class="head-actions">
    {#if status}<span class="mono muted">lido às {new Date(status.readAtMs).toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' })}</span>{/if}
    <button class="btn ghost sm" type="button" disabled={isReading || isSending || status?.task != null} onclick={() => read(true)} data-aioson-id="docker-read-again"
      >{isReading ? 'Lendo…' : 'Ler de novo'}</button
    >
  </div>
</div>

{#if !status}
  <section class="panel" data-state={readError ? 'error' : 'loading'} aria-busy={!readError} data-aioson-id="docker-loading">
    {#if readError}
      <p role="alert">Não foi possível ler o Docker ({readError}).</p>
    {:else}
      <div class="progress"><span style="width: 40%"></span></div>
      <p class="mono muted" style="margin-top: 8px">lendo o Docker Desktop, o disco virtual e as distros WSL…</p>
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
            <span class="eyebrow">tamanho no {disk.isOnC ? 'C:' : disk.path.slice(0, 2)}</span>
            <b>{disk.sizeBytes !== null ? formatBytes(disk.sizeBytes) : '—'}</b>
            <span class="mono muted">{disk.path}</span>
            <span class="muted source">{SOURCE_LABEL[disk.source]}</span>
          </div>
          <div class="cell" data-aioson-id="docker-usage">
            <span class="eyebrow">uso real dentro</span>
            <b>{usageTotal !== null ? formatBytes(usageTotal) : '—'}</b>
            {#if status.usage}
              <span class="mono muted">
                imagens {formatBytes(status.usage.images.sizeBytes)} · cache de build {formatBytes(status.usage.buildCache.sizeBytes)} · volumes
                {formatBytes(status.usage.volumes.sizeBytes)} · containers {formatBytes(status.usage.containers.sizeBytes)}
              </span>
            {:else}
              <span class="mono muted">o Docker precisa estar rodando, no contexto local, para medir</span>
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
          <button class="btn ghost sm" type="button" onclick={runAgain} data-aioson-id="docker-run-again">Rodar o fluxo de novo</button>
        {/if}
      </section>
    {:else}
      <section class="panel span-8 empty-state" data-state="empty" data-aioson-id="docker-empty">
        <h2 class="voice-human">{status.engine === 'notInstalled' ? 'Sem Docker Desktop neste PC.' : 'Disco do Docker não encontrado.'}</h2>
        <p>
          {status.engine === 'notInstalled'
            ? 'Não há disco do Docker para limpar. As distros WSL continuam listadas ao lado.'
            : 'O app procurou no local configurado no Docker Desktop, na pasta da distro docker-desktop e no local padrão.'}
        </p>
      </section>
    {/if}

    <div class="span-4 side-col">
      <section class="panel" data-aioson-id="docker-move-guide">
        <h2 class="side-title">Mover o disco do Docker para o D:</h2>
        {#if disk && !disk.isOnC}
          <div class="banner ok" data-state="success" data-aioson-id="docker-disk-moved">
            <svg class="i lg" aria-hidden="true"><use href="#i-check" /></svg>
            <div class="b-body">
              <b>O disco do Docker não está mais no C:</b>
              <p class="mono">{disk.path}</p>
            </div>
          </div>
        {:else}
          <p class="soft" style="margin: 0">
            Depois de mover, o Docker cresce fora do C:. Ganho no C: hoje: {disk?.sizeBytes != null ? formatBytes(disk.sizeBytes) : '—'}.
          </p>
          {#if status.moveNeedsUpdate}
            <div class="banner warn" style="margin-top: 12px" data-aioson-id="docker-update-first">
              <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
              <div class="b-body">
                <b>Atualize o Docker Desktop antes de mover</b>
                <p>
                  A {status.desktopVersion} tem bugs que podem apagar o disco numa mudança interrompida. Use a 4.98.0 ou mais nova.
                </p>
              </div>
            </div>
          {/if}
          <ol class="guide-steps">
            {#if status.moveNeedsUpdate}<li>Atualizar o Docker Desktop para a 4.98.0 ou mais nova.</li>{/if}
            <li>Limpar e compactar antes (passos 1 a 3): a cópia fica menor.</li>
            <li>Fazer backup dos volumes nomeados.</li>
            <li>Abrir o Docker Desktop em <code>Settings › Resources › Advanced</code>.</li>
            <li>Em <code>Disk image location</code>, escolher uma pasta no D: fora da instalação do Docker, como <code>D:\Docker</code>.</li>
            <li>Aplicar e reiniciar. O Docker copia o disco sozinho; nunca mova o arquivo à mão.</li>
          </ol>
          <button class="btn zinco sm" type="button" disabled={status.task != null} onclick={openDesktop} data-aioson-id="docker-open-desktop"
            >Abrir o Docker Desktop</button
          >
        {/if}
      </section>

      <section class="panel" data-aioson-id="docker-wsl-distros">
        <h2 class="side-title">Distros WSL</h2>
        {#if distrosOnC.length > 0}
          <p class="soft" style="margin: 0 0 8px">{distrosOnC.length === 1 ? 'Uma distro está' : `${distrosOnC.length} distros estão`} no C:.</p>
        {/if}
        {#if status.distros.length === 0}
          <p class="soft" style="margin: 0">Nenhuma distro WSL registrada.</p>
        {:else}
          <ul class="distro-list">
            {#each status.distros as distro (distro.name)}
              <li data-aioson-id="distro-{distro.name}">
                <div class="d-head">
                  <b>{distro.name}</b>
                  {#if distro.isOnC}<span class="chip warn">no C:</span>{/if}
                  {#if distro.isRunning}<span class="chip ok"><span class="dot"></span>rodando</span>{/if}
                  <span class="mono muted size">{distro.sizeBytes !== null ? formatBytes(distro.sizeBytes) : ''}</span>
                </div>
                <span class="mono muted d-path">{distro.vhdPath}</span>
                {#if distro.isOnC && distro.isDocker}
                  <p class="hint">Sai do C: junto com o disco do Docker, pelo guia acima.</p>
                {:else if distro.moveHint}
                  <p class="hint">Para mover: <code>{distro.moveHint}</code></p>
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
    consequence={PRUNE_CONSEQUENCE}
    confirmLabel="Limpar {formatBytes(selectedBytes)}"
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
    title={STOP_TITLE}
    consequence={stopConsequence(status.runningContainers, status.runningDistros, isContainerListKnown(status.engine))}
    confirmLabel={stopLabel(status.runningContainers)}
    tone="solid-zinco"
    dataId="docker-stop-modal"
    onConfirm={confirmStop}
    onCancel={() => (modal = null)}
  >
    {#if status.runningContainers.length > 0}
      <ul class="m-list" aria-label="Containers em execução">
        {#each status.runningContainers as name (name)}<li>{name}</li>{/each}
      </ul>
    {/if}
  </ConfirmModal>
{/if}

{#if status && modal === 'compact'}
  <ConfirmModal
    title={COMPACT_TITLE}
    consequence={COMPACT_CONSEQUENCE}
    confirmLabel="Compactar o disco"
    tone="solid-zinco"
    isConfirmDisabled={!isPluggedIn}
    dataId="docker-compact-modal"
    onConfirm={confirmCompact}
    onCancel={() => (modal = null)}
  >
    <ul class="guide-steps">
      <li>Faça backup dos volumes nomeados antes.</li>
      <li>Não abra o Docker nem o WSL até terminar.</li>
      <li>{disk?.sizeBytes != null ? `${formatBytes(disk.sizeBytes)} em ` : ''}<code>{disk?.path}</code></li>
    </ul>
    <div class="opt plugged">
      <button class="cb" type="button" role="checkbox" aria-checked={isPluggedIn} aria-labelledby="plugged-label" onclick={() => (isPluggedIn = !isPluggedIn)} data-aioson-id="docker-plugged-in">
        {#if isPluggedIn}<svg class="i" aria-hidden="true"><use href="#i-check" /></svg>{/if}
      </button>
      <div class="lbl" id="plugged-label">O PC está na tomada</div>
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
