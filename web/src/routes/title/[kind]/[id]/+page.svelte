<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { Button, Drawer, EmptyState, ErrorState, Skeleton, errorMessage, pushToast } from '@aelytud/kronos-ui';
  import { untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { browseApi } from '$lib/api/browse.js';
  import { personalApi } from '$lib/api/personal.js';
  import Backdrop from '$lib/components/Backdrop.svelte';
  import Clamped from '$lib/components/Clamped.svelte';
  import EpisodeList from '$lib/components/EpisodeList.svelte';
  import MediaRow from '$lib/components/MediaRow.svelte';
  import Names from '$lib/components/Names.svelte';
  import RelatedRows from '$lib/components/RelatedRows.svelte';
  import SceneCard from '$lib/components/SceneCard.svelte';
  import SourceList from '$lib/components/SourceList.svelte';
  import StaleNote from '$lib/components/StaleNote.svelte';
  import TitleActions from '$lib/components/TitleActions.svelte';
  import TitleDetails from '$lib/components/TitleDetails.svelte';
  import TitleEditor from '$lib/components/TitleEditor.svelte';
  import TitleHead from '$lib/components/TitleHead.svelte';
  import TrailerDialog from '$lib/components/TrailerDialog.svelte';
  import { dateText, episodeCode, episodeLine, languageName, minutes, runtimeText } from '$lib/format.js';
  import { kindParam, personHref, watchHref } from '$lib/links.js';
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

  let trailer = $state(false);

  /* ---------- what is known ---------- */

  /** Where the person is in the video that "Play" opens. */
  const place = $derived.by(() => {
    const p = title?.progress.find((x) => x.videoId === videoId);
    return p && !p.watched && p.positionSecs > 0 && p.durationSecs > 0 ? p : null;
  });
  const nextEpisode = $derived(kind === 'series' ? (title?.episodes.find((e) => e.videoId === videoId) ?? null) : null);
  /** Under the buttons: which episode comes and how much is left. */
  const placeText = $derived(
    [nextEpisode && title?.next ? nextEpisode.name : null, place ? `${minutes(place.durationSecs - place.positionSecs)} left` : null].filter(Boolean).join(', ')
  );

  const file = $derived(title?.files[0] ?? null);
  const facts = $derived.by(() => {
    if (!title) return [];
    if (isLocal && file)
      return [
        title.runtime ? runtimeText(title.runtime) : file.durationSecs ? minutes(file.durationSecs) : null,
        file.resolution,
        file.audioLanguages.map(languageName).join(', '),
        title.year ? null : dateText(file.modifiedAt)
      ];
    const seasons = new Set(title.episodes.map((e) => e.season).filter((n) => n > 0)).size;
    return [kind === 'series' ? (seasons > 1 ? `${seasons} seasons` : null) : runtimeText(title.runtime), title.files.length > 0 && kind === 'movie' ? 'On this server' : null];
  });
  const scenes = $derived(kind === 'movie' ? (title?.files.find((f) => f.scenes.length > 0)?.scenes ?? []) : []);
  const isBare = $derived(title !== null && isLocal && title.editable && !title.description);
</script>

<svelte:head><title>{title?.name ?? 'Title'}, Acheron</title></svelte:head>

<div class="page">
  {#if res.loading}
    <div aria-busy="true" aria-label="Loading">
      <div class="ghost-head"><Skeleton width={300} height={64} /><Skeleton width={260} /><Skeleton lines={3} /><Skeleton width={240} height={40} /></div>
      {#if kind === 'series'}
        <div class="ghost-list">
          {#each { length: 4 } as _, i (i)}
            <div class="ghost-row"><Skeleton shape="block" height="auto" /><div><Skeleton width="30%" /><Skeleton lines={2} /></div></div>
          {/each}
        </div>
      {/if}
    </div>
  {:else if !title}
    <div class="alone">
      {#if res.code === 'not_found'}
        <EmptyState title="This title does not exist" description="It may have been removed from the library or from the catalog.">
          {#snippet action()}<Button href="/">Go to the start page</Button>{/snippet}
        </EmptyState>
      {:else}
        <ErrorState title="Could not load this title" description={res.error ?? undefined} onretry={() => void load()} />
      {/if}
    </div>
  {:else}
    {#if res.error}<div class="note"><StaleNote message={res.error} busy={res.busy} onretry={() => void load()} /></div>{/if}
    <Backdrop src={title.background} poster={title.poster}>
      <TitleHead {title} {facts} />
      {#if title.description}
        {#key title.id}<Clamped text={title.description} />{/key}
      {:else if isBare}
        <p class="invite">Only the file is known so far. Add a name, a text or the people in it, and it looks like any other title.</p>
      {/if}
      {#if title.directors.length > 0 || title.cast.length > 0}
        <p class="credits">
          {#if title.directors.length > 0}<span>Directed by <Names names={title.directors.slice(0, 2)} href={personHref} /></span>{/if}
          {#if title.cast.length > 0}<span>With <Names names={title.cast.slice(0, 3)} href={personHref} /></span>{/if}
        </p>
      {/if}
      <div class="acts">
        <div class="main">
          {#if upcoming}
            <Button variant="primary" icon="clock" disabled>Not released yet</Button>
          {:else if videoId}
            <Button variant="primary" icon="play" href={watchHref(kind, id, videoId)}>{playLabel}</Button>
            {#if !isLocal || title.files.length > 1}<Button icon="layers" onclick={() => (sourcesFor = videoId)}>Choose source</Button>{/if}
          {/if}
          {#if title.trailer}<Button icon="monitor" onclick={() => (trailer = true)}>Trailer</Button>{/if}
          {#if isBare}<Button icon="pencil" onclick={() => (editing = true)}>Add details</Button>{/if}
        </div>
        <TitleActions
          inList={isLocal ? null : title.inWatchlist}
          watched={kind === 'movie' && !upcoming ? movieWatched : null}
          opinion={isLocal ? undefined : title.opinion}
          busy={{ list: savingList, watched: saving.has(id), opinion: savingOpinion }}
          onlist={() => void toggleList()}
          onwatched={() => void setWatched([id], !movieWatched)}
          onopinion={(liked) => void say(liked)}
          onedit={title.editable && !isBare ? () => (editing = true) : undefined}
        />
        {#if placeText}
          <div class="place">
            {#if place}<span class="bar" aria-hidden="true"><i style:transform="scaleX({Math.min(1, place.positionSecs / place.durationSecs)})"></i></span>{/if}
            <span>{placeText}</span>
          </div>
        {/if}
      </div>
    </Backdrop>

    <div class="below">
      {#if kind === 'series'}
        <div class="episodes">
          {#if title.episodes.length > 0}
            {#key title.id}<EpisodeList {title} {saving} onwatched={(ids, watched) => void setWatched(ids, watched)} onsources={(v) => (sourcesFor = v)} />{/key}
          {:else}
            <EmptyState align="start" title="No episodes known" description="The catalog lists this series without episodes." />
          {/if}
        </div>
      {/if}
      {#if scenes.length > 0}
        <MediaRow title={scenes.some((s) => s.title) ? 'Chapters' : 'Scenes'} items={scenes} key={(s) => String(s.atSecs)} wide>
          {#snippet card(scene)}<SceneCard {scene} href={watchHref(kind, id, id, null, scene.atSecs)} />{/snippet}
        </MediaRow>
      {/if}
      <RelatedRows {kind} {id} />
      <TitleDetails {title} onsources={() => (sourcesFor = videoId)} />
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

{#if trailer && title?.trailer}<TrailerDialog video={title.trailer} name={title.name} onclose={() => (trailer = false)} />{/if}

{#if editing && title}
  <TitleEditor {kind} {id} onclose={() => (editing = false)} onchanged={() => void load()} />
{/if}

<style>
  .note {
    padding: var(--space-4) var(--s-gutter) 0;
  }
  .alone {
    padding: var(--space-8) var(--s-gutter) 0;
  }
  .invite,
  .credits {
    margin: var(--space-3) 0 0;
    color: var(--ink-muted);
    line-height: 22px;
  }
  .invite {
    font-size: 15px;
    line-height: 23px;
    text-wrap: pretty;
  }
  .credits span {
    display: block;
  }
  .credits span :global(a) {
    color: var(--ink);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    /* The row of pictures starts 10 px further left, see TitleActions. */
    gap: var(--space-2) var(--space-5);
    margin-top: var(--space-6);
  }
  .main {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
  .main :global(.u-btn) {
    height: 40px;
    padding: 0 var(--space-4);
  }
  .place {
    flex-basis: 100%;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    margin-top: var(--space-1);
    font-size: 13px;
    line-height: 18px;
    color: var(--ink-muted);
  }
  .bar {
    flex: none;
    width: 160px;
    height: 4px;
    border-radius: 2px;
    background: var(--bg-300);
    overflow: hidden;
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--accent);
    transform-origin: left;
  }
  .below {
    display: flex;
    flex-direction: column;
    gap: var(--space-12);
    padding-top: var(--space-12);
  }
  .episodes {
    min-width: 0;
    padding: 0 var(--s-gutter);
  }
  .ghost-head {
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: var(--space-4);
    height: var(--hero-h);
    padding: 0 var(--s-gutter);
  }
  .ghost-head > :global(*) {
    max-width: 520px;
  }
  .ghost-list {
    padding: var(--space-12) var(--s-gutter) 0;
  }
  .ghost-row {
    display: grid;
    grid-template-columns: 208px minmax(0, 560px);
    gap: var(--space-4);
    padding: var(--space-4) 0;
    border-top: 1px solid var(--line);
  }
  .ghost-row > :global(:first-child) {
    aspect-ratio: 16 / 9;
  }
  .ghost-row > div {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  @media (max-width: 720px) {
    .acts,
    .main {
      width: 100%;
    }
    .main > :global(*) {
      flex: 1 1 0;
      min-width: 0;
    }
    .main > :global(:first-child) {
      flex-basis: 100%;
    }
    .main :global(.u-btn) {
      width: 100%;
      height: 44px;
    }
    .place {
      order: -1;
      margin: 0 0 var(--space-1);
    }
    .place .bar {
      flex: 1;
    }
    .below {
      gap: var(--space-8);
      padding-top: var(--space-8);
    }
    .ghost-head {
      height: 118vw;
    }
    .ghost-row {
      grid-template-columns: 136px minmax(0, 1fr);
    }
  }
</style>
