<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { Button, Drawer, EmptyState, ErrorState, Skeleton, errorMessage, pushToast } from '@aelytud/kronos-ui';
  import { untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { browseApi } from '$lib/api/browse.js';
  import { personalApi } from '$lib/api/personal.js';
  import Backdrop from '$lib/components/Backdrop.svelte';
  import EpisodeList from '$lib/components/EpisodeList.svelte';
  import SourceList from '$lib/components/SourceList.svelte';
  import StaleNote from '$lib/components/StaleNote.svelte';
  import TitleEditor from '$lib/components/TitleEditor.svelte';
  import TitleHead from '$lib/components/TitleHead.svelte';
  import { episodeCode, episodeLine } from '$lib/format.js';
  import { kindParam, watchHref } from '$lib/links.js';
  import { Resource } from '$lib/state/resource.svelte.js';
  import type { TitlePage } from '$lib/types/media.js';

  const kind = $derived(kindParam(page.params.kind));
  const id = $derived(page.params.id ?? '');

  const res = new Resource<TitlePage>();
  const load = (): Promise<void> => res.load(() => browseApi.title(kind, id));
  $effect(() => {
    void [kind, id];
    untrack(() => {
      res.reset();
      void load();
    });
  });

  const title = $derived(res.data);
  const isLocal = $derived(id.startsWith('local:'));

  /* ---------- play ---------- */

  const firstEpisode = $derived(title?.episodes.find((e) => e.season > 0) ?? title?.episodes[0] ?? null);
  const videoId = $derived(title?.next?.videoId ?? (kind === 'movie' ? id : (firstEpisode?.videoId ?? null)));
  const upcoming = $derived.by(() => {
    if (!title || kind === 'movie' || title.episodes.length === 0) return false;
    return title.episodes.every((e) => e.releasedAt && new Date(e.releasedAt).getTime() > Date.now());
  });
  const playLabel = $derived.by(() => {
    const next = title?.next;
    if (!next) return kind === 'series' && firstEpisode ? `Play ${episodeCode(firstEpisode.season, firstEpisode.episode)}` : 'Play';
    const code = episodeCode(next.season, next.episode);
    return [next.positionSecs > 0 ? 'Resume' : 'Play', code].filter(Boolean).join(' ');
  });

  /* ---------- list and watched marks ---------- */

  let savingList = $state(false);
  const saving = new SvelteSet<string>();

  async function toggleList(): Promise<void> {
    if (!title) return;
    const add = !title.inWatchlist;
    savingList = true;
    try {
      if (add) await personalApi.addToWatchlist(kind, id);
      else await personalApi.removeFromWatchlist(kind, id);
      if (res.data) res.data = { ...res.data, inWatchlist: add };
    } catch (err) {
      pushToast({ title: 'Could not change your list', description: errorMessage(err), tone: 'danger' });
    } finally {
      savingList = false;
    }
  }

  async function setWatched(videoIds: string[], watched: boolean): Promise<void> {
    for (const v of videoIds) saving.add(v);
    try {
      await personalApi.setWatched(kind, id, videoIds, watched);
      await load();
    } catch (err) {
      pushToast({ title: 'Could not save the mark', description: errorMessage(err), tone: 'danger' });
    } finally {
      for (const v of videoIds) saving.delete(v);
    }
  }

  const movieWatched = $derived(kind === 'movie' && (title?.progress.some((p) => p.watched) ?? false));

  let savingOpinion = $state(false);
  /** A second press takes it back. */
  async function say(liked: boolean): Promise<void> {
    if (!title) return;
    const opinion = title.opinion === liked ? null : liked;
    savingOpinion = true;
    try {
      await personalApi.setOpinion(kind, id, opinion);
      if (res.data) res.data = { ...res.data, opinion };
    } catch (err) {
      pushToast({ title: 'Could not save your opinion', description: errorMessage(err), tone: 'danger' });
    } finally {
      savingOpinion = false;
    }
  }

  let editing = $state(false);

  /* ---------- sources ---------- */

  let sourcesFor = $state<string | null>(null);
  const sourcesText = $derived.by(() => {
    const e = title?.episodes.find((x) => x.videoId === sourcesFor);
    return e ? `${title?.name}, ${episodeLine(e.season, e.episode, e.name)}` : title?.name;
  });

  const credits = $derived(
    title
      ? [
          { label: title.directors.length > 1 ? 'Directors' : 'Director', value: title.directors.join(', ') },
          { label: 'Cast', value: title.cast.join(', ') },
          { label: 'Genres', value: title.genres.join(', ') },
          { label: 'Country', value: title.country ?? '' }
        ].filter((c) => c.value)
      : []
  );
  const newTab = { target: '_blank', rel: 'noopener noreferrer' };
</script>

<svelte:head><title>{title?.name ?? 'Title'}, Acheron</title></svelte:head>

<div class="page">
  {#if res.loading}
    <div class="ghost" aria-busy="true" aria-label="Loading">
      <div class="ghost-head"><Skeleton width={300} height={64} /><Skeleton width={260} /><Skeleton lines={3} /><Skeleton width={240} height={32} /></div>
      {#if kind === 'series'}
        {#each { length: 4 } as _, i (i)}
          <div class="ghost-row"><Skeleton shape="block" height={117} /><div><Skeleton width="30%" /><Skeleton lines={2} /></div></div>
        {/each}
      {/if}
    </div>
  {:else if !title}
    {#if res.code === 'not_found'}
      <EmptyState title="This title does not exist" description="It may have been removed from the library or from the catalog.">
        {#snippet action()}<Button href="/">Go to the start page</Button>{/snippet}
      </EmptyState>
    {:else}
      <ErrorState title="Could not load this title" description={res.error ?? undefined} onretry={() => void load()} />
    {/if}
  {:else}
    {#if res.error}<div class="note"><StaleNote message={res.error} busy={res.busy} onretry={() => void load()} /></div>{/if}
    <Backdrop src={title.background}>
      <TitleHead {title} facts={[title.runtime, title.libraryVideoIds.length > 0 && kind === 'movie' ? 'On this server' : null]} />
      {#if title.description}<p class="about">{title.description}</p>{/if}
      <div class="acts">
        {#if upcoming}
          <Button variant="primary" icon="clock" disabled>Not released yet</Button>
        {:else if videoId}
          <Button variant="primary" icon="play" href={watchHref(kind, id, videoId)}>{playLabel}</Button>
          <Button icon="layers" onclick={() => (sourcesFor = videoId)}>Choose source</Button>
        {/if}
        {#if !isLocal}
          <Button icon={title.inWatchlist ? 'check' : 'plus'} loading={savingList} aria-pressed={title.inWatchlist} onclick={() => void toggleList()}>My list</Button>
        {/if}
      </div>
      <div class="acts is-quiet">
        {#if kind === 'movie' && !upcoming}
          <Button variant="ghost" icon={movieWatched ? 'check-circle' : 'check'} aria-pressed={movieWatched} loading={saving.has(id)} onclick={() => void setWatched([id], !movieWatched)}>
            {movieWatched ? 'Watched' : 'Mark as watched'}
          </Button>
        {/if}
        {#if !isLocal}
          <Button variant="ghost" icon={title.opinion === true ? 'check' : 'star'} aria-pressed={title.opinion === true} disabled={savingOpinion} tooltip="Shows more like this on your start page" onclick={() => void say(true)}>{title.opinion === true ? 'Liked' : 'Like'}</Button>
          <Button variant="ghost" icon={title.opinion === false ? 'check' : 'eye-off'} aria-pressed={title.opinion === false} disabled={savingOpinion} tooltip="Keeps it and similar titles off your start page" onclick={() => void say(false)}>Not for me</Button>
        {/if}
        {#if title.editable}
          <Button variant="ghost" icon="pencil" onclick={() => (editing = true)}>Edit</Button>
        {/if}
        {#if title.trailer}
          <Button variant="ghost" icon="external-link" href="https://www.youtube.com/watch?v={encodeURIComponent(title.trailer)}" {...newTab} tooltip="Opens YouTube">Trailer</Button>
        {/if}
      </div>
    </Backdrop>

    <div class={['below', { 'is-series': kind === 'series' }]}>
      {#if kind === 'series'}
        <div class="episodes">
          {#if title.episodes.length > 0}
            <EpisodeList {title} {saving} onwatched={(ids, watched) => void setWatched(ids, watched)} onsources={(v) => (sourcesFor = v)} />
          {:else}
            <EmptyState align="start" title="No episodes known" description="The catalog lists this series without episodes." />
          {/if}
        </div>
      {/if}
      {#if credits.length > 0}
        <dl>
          {#each credits as c (c.label)}<div><dt>{c.label}</dt><dd>{c.value}</dd></div>{/each}
        </dl>
      {/if}
    </div>
  {/if}
</div>

<Drawer
  open={sourcesFor !== null}
  title="Choose source"
  description={sourcesText}
  size="md"
  onclose={() => (sourcesFor = null)}
>
  {#if sourcesFor}
    <SourceList {kind} titleId={id} videoId={sourcesFor} onpick={(s) => void goto(watchHref(kind, id, sourcesFor, s.id))} />
  {/if}
</Drawer>

{#if editing && title}
  <TitleEditor {kind} {id} onclose={() => (editing = false)} onchanged={() => void load()} />
{/if}

<style>
  .page {
    padding-top: var(--space-4);
  }
  .note {
    padding: 0 var(--s-gutter) var(--space-4);
  }
  .about {
    margin: var(--space-3) 0 0;
    max-width: 58ch;
    font-size: 15px;
    line-height: 22px;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-top: var(--space-5);
  }
  /* The words of the quiet buttons line up with the text above, not their boxes. */
  .acts.is-quiet {
    gap: 0;
    margin: var(--space-2) 0 0 calc(-1 * var(--space-3));
  }
  .below {
    padding: var(--space-8) var(--s-gutter) 0;
  }
  .below.is-series {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 280px;
    gap: var(--space-12);
  }
  .episodes {
    min-width: 0;
  }
  dl {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-5) var(--space-12);
    margin: 0;
  }
  dl div {
    max-width: 420px;
  }
  .is-series dl {
    flex-direction: column;
    flex-wrap: nowrap;
  }
  dt {
    font-size: 13px;
    line-height: 18px;
    color: var(--ink-muted);
  }
  dd {
    margin: var(--space-1) 0 0;
  }
  .ghost {
    padding: 0 var(--s-gutter);
  }
  .ghost-head {
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: var(--space-4);
    height: clamp(400px, 62vh, 620px);
    margin-bottom: var(--space-12);
    padding: var(--space-8);
    border-radius: var(--radius-lg);
    background: var(--bg-100);
  }
  .ghost-head > :global(*) {
    max-width: 520px;
  }
  .ghost-row {
    display: grid;
    grid-template-columns: 208px minmax(0, 560px);
    gap: var(--space-4);
    padding: var(--space-4) 0;
    border-top: 1px solid var(--line);
  }
  .ghost-row > div {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  @media (max-width: 1080px) {
    .below.is-series {
      grid-template-columns: minmax(0, 1fr);
      gap: var(--space-8);
    }
  }
  @media (max-width: 720px) {
    .below {
      padding-top: var(--space-6);
    }
    .ghost-row {
      grid-template-columns: 136px minmax(0, 1fr);
    }
  }
</style>
