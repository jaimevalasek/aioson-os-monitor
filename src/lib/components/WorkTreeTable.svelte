<script lang="ts">
  // Processos que o Play abriu: uma linha por árvore de trabalho ("cargo build · aioson-play"),
  // com RAM, CPU, crescimento e marcas; o detalhe mostra o comando sem segredos, a pasta, os
  // processos e a sessão de origem (AC-PG-05 a AC-PG-09). "Fora do Play" é só informação.
  // Ações do detalhe (AC-PG-12, AC-PG-15, AC-PG-16, AC-PG-52): "Frear" ou "Soltar freio" em qualquer
  // árvore; "Pausar…" ou "Retomar" nos trabalhos pesados; "Encerrar…" (só abre o modal); "Nunca
  // tocar" ou "Tirar de nunca tocar" fora das protegidas por padrão. Na árvore protegida, pausar e
  // encerrar ficam desabilitados com o motivo.
  // "fora do Play" lists only the heavy groups (≥ 1 GB); "Abrir Gerenciador de Tarefas" shows every
  // process in Windows' own tool. Neither acts on a process outside the Play (RULE-03).
  import { openTaskManager } from '$lib/api';
  import { formatAge, formatGb, formatGrowth, heavyOutside, outsideLabel, treeWhy, type OutsideGroup, type TreeAction, type WorkTree } from '$lib/pressure';
  import { showToast } from '$lib/toasts';

  interface Props {
    trees: WorkTree[];
    outside: OutsideGroup[];
    playOpen: boolean;
    onAction?: (action: TreeAction, tree: WorkTree) => void;
    /** A árvore com uma ação esperando a resposta. */
    busyId?: string | null;
  }
  let { trees, outside, playOpen, onAction, busyId = null }: Props = $props();

  let expanded = $state<string | null>(null);
  const totalBytes = $derived(trees.reduce((sum, tree) => sum + tree.memoryBytes, 0));
  const isEmpty = $derived(trees.length === 0);
  const heavyGroups = $derived(heavyOutside(outside));

  const STALE_CHIP = { orphan: 'órfão', forgotten: 'esquecido', duplicate: 'duplicado' } as const;

  function toggle(id: string) {
    expanded = expanded === id ? null : id;
  }

  async function onOpenTaskManager() {
    try {
      await openTaskManager();
    } catch (error) {
      showToast(String(error), { tone: 'alert' });
    }
  }
</script>

<section class="panel span-7" data-aioson-id="play-trees" data-state={isEmpty ? 'empty' : 'ready'}>
  <div class="panel-head">
    <h2>Processos que o Play abriu</h2>
    <span class="mono muted">{isEmpty ? '0 árvores' : `${trees.length} ${trees.length === 1 ? 'árvore' : 'árvores'} · ${formatGb(totalBytes)}`}</span>
  </div>
  {#if isEmpty}
    <div class="empty-state" data-state="empty" style="padding: var(--s-6) 0">
      {#if playOpen}
        <h2 class="voice-human">Nenhum processo aberto pelo Play agora.</h2>
        <p class="soft">Quando um terminal ou um agente do Play rodar algo, a árvore aparece aqui com a memória e a CPU.</p>
      {:else}
        <h2 class="voice-human">O Play não está aberto.</h2>
        <p class="soft">Não há processos do Play para vigiar. A régua continua medindo a máquina, e a escada volta a agir quando o Play abrir.</p>
      {/if}
    </div>
  {:else}
    <div class="tbl-wrap">
      <table class="tbl trees">
        <thead>
          <tr><th>Trabalho</th><th style="text-align: right">RAM</th><th style="text-align: right">CPU</th><th style="text-align: right">Cresce</th></tr>
        </thead>
        <tbody>
          {#each trees as tree (tree.id)}
            {@const isOpen = expanded === tree.id}
            {@const growth = formatGrowth(tree.growthMbPerMin)}
            {@const why = treeWhy(tree)}
            <tr class="clickable" aria-expanded={isOpen} data-aioson-id="tree-{tree.id}" data-kind={tree.kind}>
              <td class="name">
                <button
                  class="btn ghost sm"
                  type="button"
                  aria-expanded={isOpen}
                  aria-label="Detalhes de {tree.label} em {tree.project}"
                  onclick={() => toggle(tree.id)}
                >
                  <div class="t-name">{tree.label}</div>
                  <div class="t-proj">
                    {tree.project}{#if tree.ports.length > 0}&nbsp;· :{tree.ports.join(', :')}{/if} · {tree.processCount} proc. · {formatAge(tree.ageSecs)}
                  </div>
                </button>
                {#if tree.stale || tree.guard || tree.brake || tree.neverTouch || tree.pausedUntilMs !== null}
                  <div class="t-chips">
                    {#if tree.pausedUntilMs !== null}<span class="chip zinco" data-aioson-id="chip-paused">pausado</span>{/if}
                    {#if tree.brake === 'brake'}<span class="chip zinco" data-aioson-id="chip-brake">freado</span>{/if}
                    {#if tree.brake === 'preventive'}<span class="chip" data-aioson-id="chip-preventive">freio preventivo</span>{/if}
                    {#if tree.stale}<span class="chip warn">{STALE_CHIP[tree.stale.kind]}</span>{/if}
                    {#if tree.guard}<span class="chip"><svg class="i" aria-hidden="true"><use href="#i-lock" /></svg>protegido</span>{/if}
                    {#if tree.neverTouch}<span class="chip"><svg class="i" aria-hidden="true"><use href="#i-shield" /></svg>nunca tocar</span>{/if}
                  </div>
                {/if}
              </td>
              <td class="r" data-label="RAM">{formatGb(tree.memoryBytes)}</td>
              <td class="r" data-label="CPU">{Math.round(tree.cpuPct)}%</td>
              <td class="r" data-label="cresce"><span class={growth.isRising ? 'grow-up' : 'grow-flat'}>{growth.text}</span></td>
            </tr>
            {#if isOpen}
              <tr class="t-detail" data-aioson-id="tree-detail-{tree.id}">
                <td colspan="4">
                  <div class="t-box">
                    <div class="cmdline" data-aioson-id="tree-command">{tree.command}</div>
                    <dl class="kv" style="margin: 0">
                      <dt>pasta</dt>
                      <dd class="mono">{tree.cwd || '—'}</dd>
                      <dt>sessão</dt>
                      <dd data-aioson-id="tree-origin">{tree.origin ?? (tree.kind === 'play' ? 'o próprio Play' : '—')}</dd>
                      <dt>processos</dt>
                      <dd>
                        <ul class="procs">
                          {#each tree.processes as name (name)}<li>{name}</li>{/each}
                        </ul>
                      </dd>
                    </dl>
                    {#if why}
                      <div class="why"><svg class="i" aria-hidden="true"><use href={tree.guard ? '#i-lock' : tree.neverTouch ? '#i-shield' : '#i-info'} /></svg>{why}</div>
                    {/if}
                    {#if onAction}
                      {@const isBusy = busyId === tree.id}
                      {@const isLocked = tree.guard !== null || tree.neverTouch !== null}
                      {@const lockReason = isLocked ? (why ?? undefined) : undefined}
                      <div class="d-actions" data-aioson-id="tree-actions">
                        {#if tree.brake === 'brake'}
                          <button class="btn sm" type="button" disabled={isBusy} onclick={() => onAction('release', tree)}>
                            <svg class="i" aria-hidden="true"><use href="#i-undo" /></svg>Soltar freio
                          </button>
                        {:else}
                          <button class="btn sm zinco" type="button" disabled={isBusy} onclick={() => onAction('brake', tree)}>Frear</button>
                        {/if}
                        {#if tree.pausedUntilMs !== null}
                          <button class="btn sm" type="button" disabled={isBusy} onclick={() => onAction('resume', tree)}>
                            <svg class="i" aria-hidden="true"><use href="#i-play" /></svg>Retomar
                          </button>
                        {:else if tree.isHeavy}
                          <button
                            class="btn sm"
                            type="button"
                            disabled={isBusy || isLocked}
                            aria-disabled={isLocked}
                            title={lockReason}
                            onclick={() => onAction('pause', tree)}
                          >
                            <svg class="i" aria-hidden="true"><use href="#i-pause" /></svg>Pausar…
                          </button>
                        {/if}
                        <button
                          class="btn sm danger"
                          type="button"
                          disabled={isBusy || isLocked}
                          aria-disabled={isLocked}
                          title={lockReason}
                          onclick={() => onAction('kill', tree)}
                        >
                          <svg class="i" aria-hidden="true"><use href="#i-stop" /></svg>Encerrar…
                        </button>
                        {#if !tree.guard}
                          <button
                            class="btn sm ghost"
                            type="button"
                            disabled={isBusy}
                            onclick={() => onAction(tree.neverTouch ? 'remove-never-touch' : 'never-touch', tree)}
                          >
                            <svg class="i" aria-hidden="true"><use href="#i-shield" /></svg>{tree.neverTouch ? 'Tirar de "nunca tocar"' : 'Nunca tocar'}
                          </button>
                        {/if}
                      </div>
                    {/if}
                  </div>
                </td>
              </tr>
            {/if}
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  <div style="margin-top: var(--s-5)" data-aioson-id="outside-play">
    <div class="outside-head">
      <span class="eyebrow">fora do Play · só informação</span>
      <button class="btn sm ghost" type="button" data-aioson-id="open-task-manager" onclick={onOpenTaskManager}>
        <svg class="i" aria-hidden="true"><use href="#i-list" /></svg>Abrir Gerenciador de Tarefas
      </button>
    </div>
    {#if heavyGroups.length > 0}
      <div class="outside">
        {#each heavyGroups as group (group.name)}
          <div><b>{formatGb(group.memoryBytes)}</b><span class="mono muted">{outsideLabel(group)}</span></div>
        {/each}
      </div>
    {:else}
      <p class="soft" style="margin: var(--s-2) 0 0">Nada pesado fora do Play.</p>
    {/if}
  </div>
</section>
