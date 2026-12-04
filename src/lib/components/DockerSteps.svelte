<script lang="ts">
  // As quatro etapas do fluxo do Docker (AC-39 a AC-42): limpar dentro, parar Docker e WSL,
  // compactar sob UAC e reiniciar. Os modais ficam na página; aqui só os estados de cada etapa.
  import type { DockerStatus } from '$lib/api';
  import { compactionGain, METHOD_LABEL, stepClass, type DockerStage, type RestartChoice } from '$lib/docker';
  import { formatBytes } from '$lib/format';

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
      <h3>Limpar dentro do Docker</h3>
      <p>Usa os comandos do próprio Docker, com ele rodando.</p>
      {#if status.task === 'pruning'}
        <div data-state="loading" aria-busy="true">
          <div class="progress indeterminate"><span></span></div>
          <p class="mono muted" style="margin-top: 8px">docker … prune · rodando os comandos confirmados</p>
        </div>
      {:else if pruneClass === 'skipped'}
        <p class="mono muted">Sem prune nesta sessão{status.pruneBlocked ? `: ${status.pruneBlocked}` : ': etapa pulada.'}</p>
      {:else if stage !== 'prune' && prune}
        <div class="banner ok" data-state="success" data-aioson-id="docker-pruned">
          <svg class="i lg" aria-hidden="true"><use href="#i-check" /></svg>
          <div class="b-body">
            <b>{prune.freedBytes === null ? 'Prune concluído' : `${formatBytes(prune.freedBytes)} liberados dentro do disco virtual`}</b>
            <p>
              O C: ainda não mudou{diskSize !== null ? `: o .vhdx continua com ${formatBytes(diskSize)}` : ''}. Para devolver o espaço ao C:,
              falta compactar.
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
                ><svg class="i" aria-hidden="true"><use href="#i-play" /></svg>Iniciar o Docker</button
              >
            {/if}
            <button class="btn ghost" type="button" disabled={isLocked} onclick={onSkipPrune} data-aioson-id="action-docker-skip-prune"
              >Pular esta etapa</button
            >
          </div>
        {:else}
          {#if usage}
            <dl class="kv">
              <dt>recuperável</dt>
              <dd>
                imagens {formatBytes(usage.images.reclaimableBytes)} · cache de build {formatBytes(usage.buildCache.reclaimableBytes)} · containers
                {formatBytes(usage.containers.reclaimableBytes)}
              </dd>
            </dl>
          {/if}
          <div class="step-actions">
            <button class="btn solid-zinco" type="button" disabled={isLocked} onclick={onPrune} data-aioson-id="action-docker-prune"
              >Limpar dentro do Docker…</button
            >
            <button class="btn ghost" type="button" disabled={isLocked} onclick={onSkipPrune} data-aioson-id="action-docker-skip-prune"
              >Pular esta etapa</button
            >
          </div>
        {/if}
      {/if}
    </div>
  </li>

  <li class="step {stepClass('stop', stage)}" data-aioson-id="docker-step-stop">
    <span class="step-n">2</span>
    <div>
      <h3>Parar o Docker e o WSL</h3>
      {#if stepClass('stop', stage) === 'done'}
        <p class="mono" style="color: var(--patina-ink)">Docker Desktop parado · nenhuma distro WSL rodando</p>
      {:else}
        <p>A compactação só funciona com o disco virtual fechado. {status.runningContainers.length > 0 ? 'Estes containers estão rodando agora:' : ''}</p>
        {#if status.engine === 'unreachable'}
          <p class="mono muted">o engine não respondeu: não dá para listar os containers agora</p>
        {/if}
        {#if status.runningContainers.length > 0}
          <ul class="ctr-list" aria-label="Containers em execução">
            {#each status.runningContainers as name (name)}<li>{name}</li>{/each}
          </ul>
        {/if}
        {#if status.runningDistros.length > 0}
          <p class="mono muted">distros WSL rodando: {status.runningDistros.join(', ')}</p>
        {/if}
        {#if status.task === 'stopping'}
          <div data-state="loading" aria-busy="true">
            <div class="progress indeterminate"><span></span></div>
            <p class="mono muted" style="margin-top: 8px">parando Docker Desktop e WSL…</p>
          </div>
        {:else if stage === 'stop'}
          <button class="btn zinco" type="button" disabled={isLocked} onclick={onStop} data-aioson-id="action-docker-stop"
            >Parar o Docker…</button
          >
        {/if}
      {/if}
    </div>
  </li>

  <li class="step {compactClass}" data-aioson-id="docker-step-compact">
    <span class="step-n">3</span>
    <div>
      <h3>Compactar o disco virtual</h3>
      {#if status.task === 'compacting'}
        <div data-state="loading" aria-busy="true">
          <div class="progress indeterminate"><span></span></div>
          <p class="mono muted" style="margin-top: 8px">
            compactando {diskSize !== null ? formatBytes(diskSize) : 'o disco'} · pode levar vários minutos; não abra o Docker nem o WSL
          </p>
        </div>
      {:else if compactClass === 'skipped'}
        <p class="mono muted">Pulada: o disco virtual não foi compactado e o C: não mudou.</p>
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
              {gain !== null ? `O C: ganhou ${formatBytes(gain)}.` : ''}
              {compaction.isDetached ? 'Disco desanexado.' : 'O disco continua anexado.'}
              {compaction.method ? `Feito com ${METHOD_LABEL[compaction.method]}.` : ''}
            </p>
            {#if compaction.status === 'recovered'}
              <p>O app fechou durante a compactação; ao reabrir, conferiu o arquivo. {compaction.error ?? ''}</p>
            {/if}
          </div>
        </div>
      {:else if stage === 'compact'}
        {#if compaction && compactionFailed}
          <div class="banner err" role="alert" data-state="error" data-aioson-id="uac-refused">
            <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
            <div class="b-body">
              <b>{compaction.status === 'refused' ? 'Permissão de administrador recusada' : 'A compactação falhou'}</b>
              <p>
                {compaction.status === 'refused' ? 'Nada foi alterado no disco virtual. O Docker continua parado.' : compaction.error}
                {compaction.status === 'failed' ? (compaction.isDetached ? ' O disco ficou desanexado.' : ' O disco continua anexado.') : ''}
              </p>
            </div>
            <div class="b-actions">
              <button class="btn sm" type="button" disabled={isLocked || status.compactBlocked !== null} onclick={onCompact}>Tentar de novo</button>
              <button class="btn ghost sm" type="button" disabled={isLocked} onclick={onSkipCompact} data-aioson-id="action-docker-skip-compact">Pular</button>
            </div>
          </div>
        {:else if status.compactBlocked}
          <div class="banner warn" data-aioson-id="docker-compact-blocked">
            <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
            <div class="b-body"><p>{status.compactBlocked}</p></div>
          </div>
        {:else}
          <p>Exige permissão de administrador. O Windows vai pedir confirmação.</p>
          <div class="step-actions">
            <button class="btn solid-zinco" type="button" disabled={isLocked} onclick={onCompact} data-aioson-id="action-docker-compact"
              ><svg class="i" aria-hidden="true"><use href="#i-shield" /></svg>Compactar o disco virtual…</button
            >
            <button class="btn ghost" type="button" disabled={isLocked} onclick={onSkipCompact} data-aioson-id="action-docker-skip-compact">Pular</button>
          </div>
        {/if}
      {:else}
        <p>Libera de fato o espaço no C:.</p>
      {/if}
    </div>
  </li>

  <li class="step {stepClass('restart', stage)}" data-aioson-id="docker-step-restart">
    <span class="step-n">4</span>
    <div>
      <h3>Reiniciar o Docker</h3>
      <p>Opcional. Containers com reinício automático voltam sozinhos.</p>
      {#if status.task === 'starting'}
        <div data-state="loading" aria-busy="true">
          <div class="progress indeterminate"><span></span></div>
          <p class="mono muted" style="margin-top: 8px">iniciando o Docker Desktop…</p>
        </div>
      {:else if stage === 'restart'}
        <div class="step-actions">
          <button class="btn zinco" type="button" disabled={isLocked} onclick={onRestart} data-aioson-id="action-docker-restart"
            ><svg class="i" aria-hidden="true"><use href="#i-play" /></svg>Reiniciar o Docker</button
          >
          <button class="btn ghost" type="button" disabled={isLocked} onclick={onLeave} data-aioson-id="action-docker-leave">Deixar parado</button>
        </div>
      {:else if stage === 'done' && restartChoice === 'started'}
        <p class="mono" style="color: var(--patina-ink)">
          Docker Desktop {status.engine === 'running' ? 'rodando' : 'iniciando'} · {status.runningContainers.length}
          {status.runningContainers.length === 1 ? 'container rodando' : 'containers rodando'}
        </p>
      {:else if stage === 'done' && restartChoice === 'left'}
        <p class="mono muted">O Docker fica parado. Inicie pelo Docker Desktop quando precisar.</p>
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
