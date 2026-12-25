<script lang="ts">
  import { Button, Select } from '@aelytud/kronos-ui';
  import type { TitlePage } from '$lib/types/media.js';
  import EpisodeRow from './EpisodeRow.svelte';

  interface Props {
    title: TitlePage;
    /** Video ids whose mark is being saved. */
    saving: ReadonlySet<string>;
    onwatched: (videoIds: string[], watched: boolean) => void;
    onsources: (videoId: string) => void;
  }
  let { title, saving, onwatched, onsources }: Props = $props();

  const seasons = $derived([...new Set(title.episodes.map((e) => e.season))]);
  let chosen = $state<number | null>(null);
  const season = $derived(chosen !== null && seasons.includes(chosen) ? chosen : (title.next?.season ?? seasons[0] ?? 1));
  const episodes = $derived(title.episodes.filter((e) => e.season === season));
  const progress = $derived(new Map(title.progress.map((p) => [p.videoId, p])));
  const local = $derived(new Set(title.libraryVideoIds));

  /** A long season is cut after the episode that comes next. */
  const SHORT = 8;
  let whole = $state(false);
  const next = $derived(episodes.findIndex((e) => e.videoId === title.next?.videoId));
  const limit = $derived(Math.max(SHORT, next + 3));
  const shown = $derived(whole || episodes.length <= limit + 2 ? episodes : episodes.slice(0, limit));

  const out = $derived(episodes.filter((e) => !e.releasedAt || new Date(e.releasedAt).getTime() <= Date.now()));
  const allWatched = $derived(out.length > 0 && out.every((e) => progress.get(e.videoId)?.watched));
  const seasonName = (n: number): string => (n === 0 ? 'Specials' : `Season ${n}`);
</script>

<section aria-labelledby="episodes">
  <header>
    <h2 class="ac-heading" id="episodes">Episodes</h2>
    {#if seasons.length > 1}
      <div class="season">
        <Select value={String(season)} options={seasons.map((n) => ({ value: String(n), label: seasonName(n) }))} onchange={(v) => (chosen = Number(v))} />
      </div>
    {:else if seasons.length === 1}
      <span class="only">{seasonName(seasons[0]!)}</span>
    {/if}
    {#if out.length > 0}
      <Button variant="ghost" size="sm" class="all" onclick={() => onwatched(out.map((e) => e.videoId), !allWatched)}>
        {allWatched ? 'Mark all as not watched' : 'Mark all as watched'}
      </Button>
    {/if}
  </header>
  <ol>
    {#each shown as episode (episode.videoId)}
      <EpisodeRow
        titleId={title.id}
        {episode}
        isNext={episode.videoId === title.next?.videoId}
        progress={progress.get(episode.videoId) ?? null}
        inLibrary={local.has(episode.videoId)}
        busy={saving.has(episode.videoId)}
        onwatched={(watched) => onwatched([episode.videoId], watched)}
        onsources={() => onsources(episode.videoId)}
      />
    {/each}
  </ol>
  {#if shown.length < episodes.length}
    <div class="rest"><Button onclick={() => (whole = true)}>Show all {episodes.length} episodes</Button></div>
  {/if}
</section>

<style>
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2) var(--space-4);
    min-height: 32px;
    margin-bottom: var(--space-4);
  }
  header > :global(.all) {
    margin-left: auto;
  }
  .season {
    width: 160px;
  }
  .only {
    color: var(--ink-muted);
  }
  .rest {
    padding-top: var(--space-4);
    border-top: 1px solid var(--line);
  }
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }
</style>
