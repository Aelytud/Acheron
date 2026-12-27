<script lang="ts">
  import { Button, ConfirmDialog, Select } from '@aelytud/kronos-ui';
  import type { Episode, TitlePage } from '$lib/types/media.js';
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

  const released = (list: Episode[]): Episode[] => list.filter((e) => !e.releasedAt || new Date(e.releasedAt).getTime() <= Date.now());
  const seen = (list: Episode[]): boolean => list.length > 0 && list.every((e) => progress.get(e.videoId)?.watched);
  const ids = (list: Episode[]): string[] => list.map((e) => e.videoId);
  const out = $derived(released(episodes));
  const seasonWatched = $derived(seen(out));
  /** Specials do not keep a series from being done. */
  const series = $derived(released(title.episodes.filter((e) => e.season !== 0 || seasons.length === 1)));
  const seriesWatched = $derived(seen(series));
  const seasonName = (n: number): string => (n === 0 ? 'Specials' : `Season ${n}`);
  const part = $derived(seasons.length > 1 ? seasonName(season) : 'All episodes');
  let clearing = $state(false);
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
      <div class="marks" role="group" aria-label="Watched">
        <Button size="sm" icon={seasonWatched ? 'check-circle' : 'check'} aria-pressed={seasonWatched} tooltip={seasonWatched ? 'Mark as not watched' : 'Mark as watched'} loading={saving.size > 1} onclick={() => { chosen = season; onwatched(ids(out), !seasonWatched); }}>
          {seasonWatched ? `${part} watched` : `Mark ${part.toLowerCase()}`}
        </Button>
        {#if seasons.length > 1}
          <Button size="sm" icon={seriesWatched ? 'check-circle' : 'check'} aria-pressed={seriesWatched} tooltip={seriesWatched ? 'Mark as not watched' : 'Mark as watched'} loading={saving.size > 1} onclick={() => { chosen = season; if (seriesWatched) clearing = true; else onwatched(ids(series), true); }}>
            {seriesWatched ? 'Whole series watched' : 'Mark whole series'}
          </Button>
        {/if}
      </div>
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

<ConfirmDialog
  bind:open={clearing}
  title="Mark the whole series as not watched?"
  description="All {series.length} episodes lose their mark and your place in them."
  confirmLabel="Mark as not watched"
  tone="danger"
  onconfirm={() => {
    clearing = false;
    onwatched(ids(series), false);
  }}
/>

<style>
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2) var(--space-4);
    min-height: 32px;
    margin-bottom: var(--space-4);
  }
  .marks {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-left: auto;
  }
  @media (max-width: 720px) {
    .marks {
      margin-left: 0;
    }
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
