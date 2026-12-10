<script lang="ts">
  // As quatro etapas do fluxo do Docker (AC-39 a AC-42): limpar dentro, parar Docker e WSL,
  // compactar sob UAC e reiniciar. Os modais ficam na página; aqui só os estados de cada etapa.
  import type { DockerStatus } from '$lib/api';
  import { compactionGain, METHOD_LABEL, stepClass, type DockerStage, type RestartChoice } from '$lib/docker';
  import { formatBytes } from '$lib/format';
  import { t } from '$lib/i18n.svelte';

  interface Props {
    status: DockerStatus;
    stage: DockerStage;
    restartChoice: RestartChoice | null;
    /** Um comando enviado e ainda sem resposta. */
    isSending: boolean;
    onPrune: () => void;
    onSkipPrune: () => void;
    onStartForPrune: () => void;
    onStop: () => void;
    onCompact: () => void;
    onSkipCompact: () => void;
    onRestart: () => void;
    onLeave: () => void;
  }
  let { status, stage, restartChoice, isSending, onPrune, onSkipPrune, onStartForPrune, onStop, onCompact, onSkipCompact, onRestart, onLeave }: Props =
    $props();

  const usage = $derived(status.usage);
  const prune = $derived(status.lastPrune);
  const compaction = $derived(status.lastCompaction);
  const isLocked = $derived(isSending || status.task !== null);
  const diskSize = $derived(status.disk?.sizeBytes ?? null);
  const gain = $derived(compaction ? compactionGain(compaction) : null);
  const compactionFailed = $derived(compaction?.status === 'refused' || compaction?.status === 'failed');
  const pruneErrors = $derived(prune?.steps.filter((step) => step.error) ?? []);
  const isCompacted = $derived(compaction?.status === 'done' || compaction?.status === 'recovered');
  // Etapa que ficou para trás sem ter rodado aparece como pulada, nunca como feita.
  const pruneClass = $derived(stepClass('prune', stage) === 'done' && !prune ? 'skipped' : stepClass('prune', stage));
  const compactClass = $derived(stepClass('compact', stage) === 'done' && !isCompacted ? 'skipped' : stepClass('compact', stage));
</script>

<ol class="stepper">
  <li class="step {pruneClass}" data-aioson-id="docker-step-prune">
    <span class="step-n">1</span>
    <div>
      <h3>{t('docker_steps.prune.title')}</h3>
      <p>{t('docker_steps.prune.subtitle')}</p>
      {#if status.task === 'pruning'}
        <div data-state="loading" aria-busy="true">
          <div class="progress indeterminate"><span></span></div>
          <p class="mono muted" style="margin-top: 8px">{t('docker_steps.prune.running')}</p>
        </div>
      {:else if pruneClass === 'skipped'}
        <p class="mono muted">
          {status.pruneBlocked ? t('docker_steps.prune.skipped_blocked', { reason: status.pruneBlocked }) : t('docker_steps.prune.skipped')}
        </p>
      {:else if stage !== 'prune' && prune}
        <div class="banner ok" data-state="success" data-aioson-id="docker-pruned">
          <svg class="i lg" aria-hidden="true"><use href="#i-check" /></svg>
          <div class="b-body">
            <b>{prune.freedBytes === null ? t('docker_steps.prune.done') : t('docker_steps.prune.freed', { size: formatBytes(prune.freedBytes) })}</b>
            <p>
              {diskSize !== null ? t('docker_steps.prune.c_unchanged_size', { size: formatBytes(diskSize) }) : t('docker_steps.prune.c_unchanged')}
            </p>
            {#each pruneErrors as step (step.command)}
              <p class="mono" style="color: var(--perigo-ink)">{step.command}: {step.error}</p>
            {/each}
          </div>
        </div>
      {:else if stage === 'prune'}
        {#if status.pruneBlocked}
          <div class="banner warn" data-state="error" data-aioson-id="docker-prune-blocked">
            <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
            <div class="b-body"><p>{status.pruneBlocked}</p></div>
          </div>
          <div class="step-actions">
            {#if status.engine === 'stopped'}
              <button class="btn zinco" type="button" disabled={isLocked} onclick={onStartForPrune}
                ><svg class="i" aria-hidden="true"><use href="#i-play" /></svg>{t('docker_steps.start_docker')}</button
              >
            {/if}
            <button class="btn ghost" type="button" disabled={isLocked} onclick={onSkipPrune} data-aioson-id="action-docker-skip-prune"
              >{t('docker_steps.skip_step')}</button
            >
          </div>
        {:else}
          {#if usage}
            <dl class="kv">
              <dt>{t('docker_steps.reclaimable')}</dt>
              <dd>
                {t('docker_steps.reclaimable_detail', {
                  images: formatBytes(usage.images.reclaimableBytes),
                  build_cache: formatBytes(usage.buildCache.reclaimableBytes),
                  containers: formatBytes(usage.containers.reclaimableBytes),
                })}
              </dd>
            </dl>
          {/if}
          <div class="step-actions">
            <button class="btn solid-zinco" type="button" disabled={isLocked} onclick={onPrune} data-aioson-id="action-docker-prune"
              >{t('docker_steps.prune.action')}</button
            >
            <button class="btn ghost" type="button" disabled={isLocked} onclick={onSkipPrune} data-aioson-id="action-docker-skip-prune"
              >{t('docker_steps.skip_step')}</button
            >
          </div>
        {/if}
      {/if}
    </div>
  </li>

  <li class="step {stepClass('stop', stage)}" data-aioson-id="docker-step-stop">
    <span class="step-n">2</span>
    <div>
      <h3>{t('docker_steps.stop.title')}</h3>
      {#if stepClass('stop', stage) === 'done'}
        <p class="mono" style="color: var(--patina-ink)">{t('docker_steps.stop.done')}</p>
      {:else}
        <p>{t('docker_steps.stop.why')} {status.runningContainers.length > 0 ? t('docker_steps.stop.containers_running') : ''}</p>
        {#if status.engine === 'unreachable'}
          <p class="mono muted">{t('docker_steps.stop.unreachable')}</p>
        {/if}
        {#if status.runningContainers.length > 0}
          <ul class="ctr-list" aria-label={t('docker.running_containers_aria')}>
            {#each status.runningContainers as name (name)}<li>{name}</li>{/each}
          </ul>
        {/if}
        {#if status.runningDistros.length > 0}
          <p class="mono muted">{t('docker_steps.stop.distros_running', { distros: status.runningDistros.join(', ') })}</p>
        {/if}
        {#if status.task === 'stopping'}
          <div data-state="loading" aria-busy="true">
            <div class="progress indeterminate"><span></span></div>
            <p class="mono muted" style="margin-top: 8px">{t('docker_steps.stop.stopping')}</p>
          </div>
        {:else if stage === 'stop'}
          <button class="btn zinco" type="button" disabled={isLocked} onclick={onStop} data-aioson-id="action-docker-stop"
            >{t('docker_steps.stop.action')}</button
          >
        {/if}
      {/if}
    </div>
  </li>

  <li class="step {compactClass}" data-aioson-id="docker-step-compact">
    <span class="step-n">3</span>
    <div>
      <h3>{t('docker_steps.compact.title')}</h3>
      {#if status.task === 'compacting'}
        <div data-state="loading" aria-busy="true">
          <div class="progress indeterminate"><span></span></div>
          <p class="mono muted" style="margin-top: 8px">
            {t('docker_steps.compact.running', { target: diskSize !== null ? formatBytes(diskSize) : t('docker_steps.compact.the_disk') })}
          </p>
        </div>
      {:else if compactClass === 'skipped'}
        <p class="mono muted">{t('docker_steps.compact.skipped')}</p>
      {:else if compaction && isCompacted && stage !== 'compact'}
        <div class="banner ok" data-state="success" data-aioson-id="docker-compacted">
          <svg class="i lg" aria-hidden="true"><use href="#i-check" /></svg>
          <div class="b-body">
            <b>
              docker_data.vhdx: {compaction.beforeBytes !== null ? formatBytes(compaction.beforeBytes) : '?'} → {compaction.afterBytes !== null
                ? formatBytes(compaction.afterBytes)
                : '?'}
            </b>
            <p>
              {gain !== null ? t('docker.compact.gain', { size: formatBytes(gain) }) : ''}
              {compaction.isDetached ? t('docker_steps.compact.detached') : t('docker_steps.compact.still_attached')}
              {compaction.method ? t('docker_steps.compact.method', { method: METHOD_LABEL[compaction.method] }) : ''}
            </p>
            {#if compaction.status === 'recovered'}
              <p>{t('docker_steps.compact.recovered')} {compaction.error ?? ''}</p>
            {/if}
          </div>
        </div>
      {:else if stage === 'compact'}
        {#if compaction && compactionFailed}
          <div class="banner err" role="alert" data-state="error" data-aioson-id="uac-refused">
            <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
            <div class="b-body">
              <b>{compaction.status === 'refused' ? t('docker_steps.compact.refused_title') : t('docker_steps.compact.failed_title')}</b>
              <p>
                {compaction.status === 'refused' ? t('docker_steps.compact.refused_body') : compaction.error}
                {compaction.status === 'failed'
                  ? ` ${compaction.isDetached ? t('docker_steps.compact.left_detached') : t('docker_steps.compact.still_attached')}`
                  : ''}
              </p>
            </div>
            <div class="b-actions">
              <button class="btn sm" type="button" disabled={isLocked || status.compactBlocked !== null} onclick={onCompact}>{t('docker_steps.retry')}</button>
              <button class="btn ghost sm" type="button" disabled={isLocked} onclick={onSkipCompact} data-aioson-id="action-docker-skip-compact">{t('docker_steps.skip')}</button>
            </div>
          </div>
        {:else if status.compactBlocked}
          <div class="banner warn" data-aioson-id="docker-compact-blocked">
            <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
            <div class="b-body"><p>{status.compactBlocked}</p></div>
          </div>
        {:else}
          <p>{t('docker_steps.compact.needs_admin')}</p>
          <div class="step-actions">
            <button class="btn solid-zinco" type="button" disabled={isLocked} onclick={onCompact} data-aioson-id="action-docker-compact"
              ><svg class="i" aria-hidden="true"><use href="#i-shield" /></svg>{t('docker_steps.compact.action')}</button
            >
            <button class="btn ghost" type="button" disabled={isLocked} onclick={onSkipCompact} data-aioson-id="action-docker-skip-compact">{t('docker_steps.skip')}</button>
          </div>
        {/if}
      {:else}
        <p>{t('docker_steps.compact.frees')}</p>
      {/if}
    </div>
  </li>

  <li class="step {stepClass('restart', stage)}" data-aioson-id="docker-step-restart">
    <span class="step-n">4</span>
    <div>
      <h3>{t('docker_steps.restart.title')}</h3>
      <p>{t('docker_steps.restart.subtitle')}</p>
      {#if status.task === 'starting'}
        <div data-state="loading" aria-busy="true">
          <div class="progress indeterminate"><span></span></div>
          <p class="mono muted" style="margin-top: 8px">{t('docker_steps.restart.starting')}</p>
        </div>
      {:else if stage === 'restart'}
        <div class="step-actions">
          <button class="btn zinco" type="button" disabled={isLocked} onclick={onRestart} data-aioson-id="action-docker-restart"
            ><svg class="i" aria-hidden="true"><use href="#i-play" /></svg>{t('docker_steps.restart.title')}</button
          >
          <button class="btn ghost" type="button" disabled={isLocked} onclick={onLeave} data-aioson-id="action-docker-leave">{t('docker_steps.restart.leave')}</button>
        </div>
      {:else if stage === 'done' && restartChoice === 'started'}
        <p class="mono" style="color: var(--patina-ink)">
          {t(status.engine === 'running' ? 'docker_steps.restart.running' : 'docker_steps.restart.starting_state', {
            containers: t('docker_steps.restart.containers', { count: status.runningContainers.length }),
          })}
        </p>
      {:else if stage === 'done' && restartChoice === 'left'}
        <p class="mono muted">{t('docker.left_stopped')}</p>
      {/if}
    </div>
  </li>
</ol>

<style>
  .step-actions {
    display: flex;
    gap: var(--s-2);
    flex-wrap: wrap;
  }
  .progress.indeterminate span {
    width: 35%;
    animation: slide 1.4s ease-in-out infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(290%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .progress.indeterminate span {
      animation: none;
      width: 100%;
      opacity: 0.5;
    }
  }
</style>
