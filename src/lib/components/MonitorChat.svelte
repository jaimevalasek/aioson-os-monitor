<script lang="ts">
  import { onMount, onDestroy, tick, untrack, type Snippet } from 'svelte';
  import { askMonitor, cancelMonitor, clearMonitor, type Candidate, type ChatScope } from '$lib/api';
  import { isSelectionTouched, settingsView, reviewSelection } from '$lib/app-state';
  import { resetUndo } from '$lib/selection-comparison';
  import SelectionComparison from './SelectionComparison.svelte';
  import { pressureView } from '$lib/pressure';
  import { conversations, modelLabel, type ChatTurn } from '$lib/monitor-chat';
  import { formatBytes, formatClockSeconds } from '$lib/format';
  import { t } from '$lib/i18n.svelte';
  import ConfirmModal from './ConfirmModal.svelte';

  interface Props {
    scope: ChatScope;
    items?: Candidate[];
    excluded?: number;
    report?: number | null;
    reviewVersion?: number;
    blocked?: boolean;
    open?: boolean;
    children: Snippet;
  }
  let { scope, items = [], excluded = 0, report = null, reviewVersion = 0, blocked = false, open = $bindable(false), children }: Props = $props();
  const thread = $derived(conversations[scope]);
  const health = $derived(scope === 'health');
  const view = $derived($pressureView);
  const stamp = $derived(health ? view?.recovery?.episode?.trigger.atMs ?? view?.episodeStartedAtMs ?? null : report);
  const emergency = $derived(view?.memoryState === 'emergency');
  const settings = $derived($settingsView?.settings);
  const provider = $derived(settings?.aiProvider ?? 'none');
  const key = $derived(JSON.stringify([stamp, reviewVersion, provider, settings?.aiModels, settings?.aiFallback,
    items.map(c => [c.id,c.category,c.review?.applied,c.sizeBytes,c.isActive])]));
  let turns = $state.raw<ChatTurn[]>([]);
  let revision = $state(0);
  let draft = $state('');
  let busy = $state(false);
  let message = $state('');
  let guide = $state(true);
  let clearing = $state(false);
  let trigger: HTMLButtonElement;
  let input = $state<HTMLInputElement>();
  let feed = $state<HTMLDivElement>();

  function stop(id: number | null, note: string) {
    if (id === null) return;
    busy = false;
    message = note;
    void cancelMonitor(scope, id).catch(() => {});
  }
  $effect(() => {
    const current = key;
    const urgent = emergency;
    untrack(() => {
      stop(thread.sync(current), t('chat.stale'));
      if (urgent) stop(thread.cancel(), t('chat.emergency'));
      revision = thread.revision;
      turns = thread.turns;
    });
  });
  onMount(() => {
    if (location.hash === '#monitor') void show();
  });
  onDestroy(() => stop(thread.cancel(), ''));
  async function show() {
    open = true;
    await tick();
    input?.focus({preventScroll:true});
    input?.closest('aside')?.scrollIntoView({block:'nearest'});
  }
  function close() {
    open = false;
    trigger?.focus();
  }
  async function clear() {
    if (!health) resetUndo();
    clearing = false;
    stop(thread.cancel(), '');
    thread.turns = turns = [];
    message = draft = '';
    try { await clearMonitor(scope); } catch (error) { message = String(error); }
  }
  async function send() {
    const text = draft.trim();
    if (busy || emergency || provider === 'none' || clearing) return;
    const requestId = thread.begin(text);
    if (requestId === null) return;
    if (!health && items.length) isSelectionTouched.set(true);
    const submitted = key;
    const names = Object.fromEntries(items.map(c => [c.id, c.path]));
    busy = true;
    message = '';
    try {
      const result = await askMonitor({ scope, requestId, revision, stamp, ids: items.map(c => c.id), text });
      if (!thread.finish(requestId)) return;
      busy = false;
      if (submitted !== key || emergency) { message = t('chat.stale'); return; }
      thread.turns = turns = [...turns.slice(-5), { question: text, result, requestId, stamp, reviewVersion, revision, names }];
      draft = '';
      await tick();
      if (feed) feed.scrollTop = feed.scrollHeight;
      if (!blocked && !clearing) input?.focus();
    } catch (error) {
      if (thread.finish(requestId)) {
        busy = false;
        message = String(error);
      }
    }
  }
</script>

<div class="launch">
  <button type="button" class="btn zinco sm" data-aioson-id="open-monitor" bind:this={trigger}
    aria-expanded={open} onclick={() => open ? close() : show()}>{t('chat.title')}</button>
</div>
<div class:workspace={open}>
  <div class="surface">{@render children()}</div>
  {#if open}
    <aside class="panel chat" aria-label={t('chat.title')} data-aioson-id="ask-monitor">
      <header>
        <div class="line"><h2>{t('chat.title')}</h2><button class="btn ghost sm" onclick={close}>{t('chat.close')}</button></div>
        <div class="line"><span class="mono zinco">{provider === 'none' ? t('chat.disabled') : modelLabel(provider,settings?.aiModels?.[provider])}</span>
          <a href={'/settings?from=' + scope + '#sec-ia'}>{t('chat.change')}</a></div>
        {#if provider !== 'none' && settings?.aiFallback}
          {@const other = provider === 'codex' ? 'claude' : 'codex'}
          <small>{t('chat.backup', { model: modelLabel(other,settings.aiModels?.[other]) })}</small>
        {/if}
        <div class="line">
          <button class="btn sm ghost" aria-expanded={guide} onclick={() => guide = !guide}>{t(guide ? 'chat.dismiss' : 'chat.guide')}</button>
          <button class="btn sm ghost" onclick={() => clearing = true}>{t('chat.clear')}</button>
        </div>
        {#if guide}<p>{t(health ? 'chat.guideHealth' : 'chat.guideReview')}</p>{/if}
      </header>
      <div class="feed" bind:this={feed} aria-live="polite">
        {#each turns as turn}
          {@const result = turn.result}
          <article>
            <b>{turn.question}</b>
            {#if turn.revision !== revision}<p class="warn">{t('chat.stale')}</p>{/if}
            <p class="mono zinco">{modelLabel(result.provider,result.preference)}</p>
            {#if result.fallback}<p>{result.fallback}</p>{/if}
            {#if result.readAt && (health || result.trace.some(c => c.op === 'pressure'))}
              <small>{t('chat.reading',{ time: formatClockSeconds(result.readAt) })}</small>
            {/if}
            {#if result.covered < result.total}<p class="warn">{t('chat.partial',{ covered: result.covered, total:result.total, missing:result.total-result.covered })}</p>{/if}
            <p class="answer">{result.answer}</p>
            {#if result.findings.length}
              <div class="mono">{t('chat.groups', {
                keep: result.findings.filter(f => f.destination === 'keep').length,
                review: result.findings.filter(f => f.destination === 'delete').length,
                quarantine: result.findings.filter(f => f.destination === 'quarantine').length
              })}</div>
            {/if}
            {#if !health && /\bvendor\b/i.test(turn.question)}<p>{t('chat.vendor')}</p>{/if}
            {#each result.findings as item}
              <div class="finding">
                <div class="mono">{item.token} · {turn.names[item.id]}</div>
                <strong>{t('chat.'+item.destination)}</strong>
                <p>{t('chat.reason.'+item.reason)}</p>
                {#if item.signals.locked_by}<p>{t('chat.lock',{ manager:item.signals.locked_by, lock:item.signals.lockfile ?? t('chat.noLock') })}</p>{/if}
                {#if item.why}<p>{item.why}</p>{/if}
              </div>
            {/each}
            <details data-aioson-id="inspect-evidence">
              <summary>{t('chat.evidence')}</summary>
              {#if !result.trace.length}<p>{t('chat.noCalls')}</p>{/if}
              {#each result.trace as call}
                <p>{call.round} · {t('chat.op.'+call.op)} · {call.tokens.join(', ')}
                  {#if !call.available}{t('chat.missing')}{/if}
                  {#if call.split}{t('chat.split',{ immediate:formatBytes(call.split[0]), held:formatBytes(call.split[1]) })}{/if}
                  {#if call.pressure?.sample}{t('chat.pressure',{ ram:call.pressure.sample.physicalPct.toFixed(1), commit:call.pressure.sample.commitPct.toFixed(1) })}{/if}
                </p>
              {/each}
              {#each result.findings as item}
                {@const s = item.signals}
                <p>{item.token} · {t(s.active ? 'chat.active' : s.usage_known ? 'chat.idle' : 'chat.missing')}
                · {t(s.changed ? 'chat.changed' : 'chat.unchanged')}
                {#if s.shared} · {t('chat.shared')}{/if}
                {#if s.rotated} · {t('chat.rotated')}{/if}
                {#if turn.names[item.id]?.endsWith('node_modules')}
                  · package.json · {t(s.manifest ? 'chat.found' : 'chat.missing')} · {s.locked_by ?? t('chat.noLock')}
                {/if}</p>
              {/each}
            </details>
          </article>
        {/each}
      </div>
      <footer>
        {#if health}
          <span class="mono">{view ? t('chat.reading',{time:formatClockSeconds(view.readAtMs)}) : t('chat.missing')}</span>
        {:else}
          {#key turns.at(-1)?.requestId}
            <SelectionComparison turn={turns.at(-1)} previous={turns.at(-2)} {revision} blocked={blocked || busy || emergency || clearing}
              onRetry={(question) => {draft = question; input?.focus();}} />
          {/key}
          <span class="mono">{t('chat.context',{ count:items.length, size:formatBytes($reviewSelection.totals.bytes), excluded })}</span>
          {#if !items.length}<p>{t('chat.empty')}</p>{/if}
        {/if}
        <details><summary>{t('chat.privacy')}</summary><p>{t('chat.data')}</p></details>
        <small>{t('chat.warning')}</small>
        <div role="status">
          {#if emergency}{t('chat.emergency')}
          {:else if busy}{t('chat.busy')}<progress aria-label={t('chat.busy')}></progress>
          {:else if message}{message}{/if}
        </div>
        {#if busy}<button class="btn" onclick={() => stop(thread.cancel(),t('chat.cancelled'))}>{t('chat.cancel')}</button>
        {:else}
          <div class="line">
            <button class="btn sm" onclick={() => draft = t(health ? 'chat.why' : 'chat.what')}>{t(health ? 'chat.why' : 'chat.what')}</button>
            {#if !health}<button class="btn sm" onclick={() => draft = t('chat.askVendor')}>{t('chat.askVendor')}</button>{/if}
          </div>
        {/if}
        <form onsubmit={event => {event.preventDefault();void send();}}>
          <input bind:this={input} bind:value={draft} aria-label={t('chat.question')} placeholder={t('chat.question')} maxlength="360" autocomplete="off" disabled={busy}/>
          <button class="btn solid-zinco sm" disabled={busy || emergency || !draft.trim() || provider==='none'}>{t(message ? 'chat.retry' : 'chat.send')}</button>
        </form>
      </footer>
    </aside>
  {/if}
</div>

{#if clearing}
  <ConfirmModal title={t('chat.clear')} consequence={t('chat.consequence')} confirmLabel={t('chat.clear')} tone="solid-danger"
    onCancel={() => clearing=false} onConfirm={clear}/>
{/if}

<style>
  .launch {display:flex;justify-content:flex-end;margin-bottom:var(--s-3)}
  .workspace {display:grid;grid-template-columns:minmax(0,1fr) 360px;gap:var(--s-4);align-items:start}
  .surface {min-width:0}
  .chat:has(:global(.scrim)) {z-index:80}
  .workspace :global(.review) {grid-template-columns:minmax(0,1fr)}
  .chat {padding:0;position:sticky;top:calc(var(--top-h) + 12px);max-height:calc(100vh - var(--top-h) - 24px);overflow:auto;font-size:var(--t-13);overflow-wrap:anywhere;line-height:1.5}
  header,footer,article {display:grid;gap:8px;padding:12px 16px}
  header {background:var(--superficie-2);border-bottom:1px solid var(--linha)}
  .line,form {display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap}
  form input {min-width:0;flex:1;background:var(--tinta);border:1px solid var(--linha-2);border-radius:var(--r-2);padding:8px;color:inherit}
  .feed {max-height:38vh;overflow:auto}
  @media(min-width:1180px){.chat{display:flex;flex-direction:column}.feed{min-height:0;flex:1 1 auto}.feed:not(:empty){min-height:144px}header,footer{flex:none}}
  .chat :is(input,summary,a,button):focus-visible {outline:2px solid var(--zinco);outline-offset:2px}
  article,.finding {border-bottom:1px solid var(--linha)}
  .finding {padding:8px 0}
  .mono,small {font-size:var(--t-12);color:var(--marfim-2)}
  p,h2 {margin:0} h2 {font-size:var(--t-16)}
  summary,a {cursor:pointer;color:var(--zinco)}
  .answer {white-space:pre-wrap}
  progress {display:block;width:100%;accent-color:var(--zinco)}
  @media(max-width:1179px){.workspace{grid-template-columns:minmax(0,1fr)}.chat{position:static;grid-row:1;max-height:none}}
  @media(prefers-reduced-motion:reduce){progress{display:none}}
</style>
