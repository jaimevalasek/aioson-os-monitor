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
  import { t } from '$lib/i18n.svelte';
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

  const staleChip = (kind: 'orphan' | 'forgotten' | 'duplicate') => t(`work_tree.stale.${kind}`);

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
    <h2>{t('work_tree.title')}</h2>
    <span class="mono muted">{isEmpty ? t('work_tree.count', { count: 0 }) : `${t('work_tree.count', { count: trees.length })} · ${formatGb(totalBytes)}`}</span>
  </div>
  {#if isEmpty}
    <div class="empty-state" data-state="empty" style="padding: var(--s-6) 0">
      {#if playOpen}
        <h2 class="voice-human">{t('work_tree.empty.title')}</h2>
        <p class="soft">{t('work_tree.empty.body')}</p>
      {:else}
        <h2 class="voice-human">{t('work_tree.closed.title')}</h2>
        <p class="soft">{t('work_tree.closed.body')}</p>
      {/if}
    </div>
  {:else}
    <div class="tbl-wrap">
      <table class="tbl trees">
        <thead>
          <tr>
            <th>{t('work_tree.col.job')}</th>
            <th style="text-align: right">RAM</th>
            <th style="text-align: right">CPU</th>
            <th style="text-align: right">{t('work_tree.col.growth')}</th>
          </tr>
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
                  aria-label={t('work_tree.details_label', { label: tree.label, project: tree.project })}
                  onclick={() => toggle(tree.id)}
                >
                  <div class="t-name">{tree.label}</div>
                  <div class="t-proj">
                    {tree.project}{#if tree.ports.length > 0}&nbsp;· :{tree.ports.join(', :')}{/if} · {t('work_tree.proc', { count: tree.processCount })} · {formatAge(tree.ageSecs)}
                  </div>
                </button>
                {#if tree.stale || tree.guard || tree.brake || tree.neverTouch || tree.pausedUntilMs !== null}
                  <div class="t-chips">
                    {#if tree.pausedUntilMs !== null}<span class="chip zinco" data-aioson-id="chip-paused">{t('work_tree.chip.paused')}</span>{/if}
                    {#if tree.brake === 'brake'}<span class="chip zinco" data-aioson-id="chip-brake">{t('work_tree.chip.braked')}</span>{/if}
                    {#if tree.brake === 'preventive'}<span class="chip" data-aioson-id="chip-preventive">{t('work_tree.chip.preventive')}</span>{/if}
                    {#if tree.stale}<span class="chip warn">{staleChip(tree.stale.kind)}</span>{/if}
                    {#if tree.guard}<span class="chip"><svg class="i" aria-hidden="true"><use href="#i-lock" /></svg>{t('work_tree.chip.protected')}</span>{/if}
                    {#if tree.neverTouch}<span class="chip"><svg class="i" aria-hidden="true"><use href="#i-shield" /></svg>{t('work_tree.chip.never_touch')}</span>{/if}
                  </div>
                {/if}
              </td>
              <td class="r" data-label="RAM">{formatGb(tree.memoryBytes)}</td>
              <td class="r" data-label="CPU">{Math.round(tree.cpuPct)}%</td>
              <td class="r" data-label={t('work_tree.col.growth_short')}><span class={growth.isRising ? 'grow-up' : 'grow-flat'}>{growth.text}</span></td>
            </tr>
            {#if isOpen}
              <tr class="t-detail" data-aioson-id="tree-detail-{tree.id}">
                <td colspan="4">
                  <div class="t-box">
                    <div class="cmdline" data-aioson-id="tree-command">{tree.command}</div>
                    <dl class="kv" style="margin: 0">
                      <dt>{t('work_tree.detail.folder')}</dt>
                      <dd class="mono">{tree.cwd || '—'}</dd>
                      <dt>{t('work_tree.detail.session')}</dt>
                      <dd data-aioson-id="tree-origin">{tree.origin ?? (tree.kind === 'play' ? t('work_tree.detail.play_itself') : '—')}</dd>
                      <dt>{t('work_tree.detail.processes')}</dt>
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
                            <svg class="i" aria-hidden="true"><use href="#i-undo" /></svg>{t('work_tree.action.release')}
                          </button>
                        {:else}
                          <button class="btn sm zinco" type="button" disabled={isBusy} onclick={() => onAction('brake', tree)}>{t('work_tree.action.brake')}</button>
                        {/if}
                        {#if tree.pausedUntilMs !== null}
                          <button class="btn sm" type="button" disabled={isBusy} onclick={() => onAction('resume', tree)}>
                            <svg class="i" aria-hidden="true"><use href="#i-play" /></svg>{t('work_tree.action.resume')}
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
                            <svg class="i" aria-hidden="true"><use href="#i-pause" /></svg>{t('work_tree.action.pause')}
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
                          <svg class="i" aria-hidden="true"><use href="#i-stop" /></svg>{t('work_tree.action.kill')}
                        </button>
                        {#if !tree.guard}
                          <button
                            class="btn sm ghost"
                            type="button"
                            disabled={isBusy}
                            onclick={() => onAction(tree.neverTouch ? 'remove-never-touch' : 'never-touch', tree)}
                          >
                            <svg class="i" aria-hidden="true"><use href="#i-shield" /></svg>{tree.neverTouch ? t('work_tree.action.remove_never_touch') : t('work_tree.action.never_touch')}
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
      <span class="eyebrow">{t('work_tree.outside.eyebrow')}</span>
      <button class="btn sm ghost" type="button" data-aioson-id="open-task-manager" onclick={onOpenTaskManager}>
        <svg class="i" aria-hidden="true"><use href="#i-list" /></svg>{t('work_tree.outside.task_manager')}
      </button>
    </div>
    {#if heavyGroups.length > 0}
      <div class="outside">
        {#each heavyGroups as group (group.name)}
          <div><b>{formatGb(group.memoryBytes)}</b><span class="mono muted">{outsideLabel(group)}</span></div>
        {/each}
      </div>
    {:else}
      <p class="soft" style="margin: var(--s-2) 0 0">{t('work_tree.outside.none')}</p>
    {/if}
  </div>
</section>
