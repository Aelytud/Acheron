<script lang="ts">
  import { Button } from '@aelytud/kronos-ui';
  import { dateText, minutes } from '$lib/format.js';
  import { watchHref } from '$lib/links.js';
  import type { Episode, Progress } from '$lib/types/media.js';
  import Artwork from './Artwork.svelte';
  import WatchBar from './WatchBar.svelte';

  interface Props {
    titleId: string;
    episode: Episode;
    progress: Progress | null;
    inLibrary: boolean;
    /** The one "Play" of the title opens. */
    isNext?: boolean;
    /** The mark is being saved. */
    busy: boolean;
    onwatched: (watched: boolean) => void;
    onsources: () => void;
  }
  let { titleId, episode, progress, inLibrary, isNext = false, busy, onwatched, onsources }: Props = $props();

  const released = $derived(!episode.releasedAt || new Date(episode.releasedAt).getTime() <= Date.now());
  const playable = $derived(released || inLibrary);
  const watched = $derived(progress?.watched ?? false);
  const left = $derived(progress && !watched && progress.positionSecs > 0 ? progress.durationSecs - progress.positionSecs : 0);
  const facts = $derived(
    [
      isNext && !progress ? 'Up next' : '',
      episode.releasedAt ? (released ? dateText(episode.releasedAt) : `Coming ${dateText(episode.releasedAt)}`) : '',
      watched ? 'Watched' : left > 0 ? `${minutes(left)} left` : '',
      inLibrary ? 'On this server' : ''
    ].filter(Boolean)
  );
</script>

<li class={{ 'is-soon': !playable }}>
  {#snippet body()}
    <span class="picture">
      <Artwork src={episode.thumbnail} title="" ratio="wide" />
      {#if progress && !watched}<WatchBar position={progress.positionSecs} duration={progress.durationSecs} />{/if}
    </span>
    <span class="text">
      <span class="name">{episode.episode}. {episode.name || `Episode ${episode.episode}`}</span>
      {#if facts.length > 0}<span class="facts">{#each facts as fact (fact)}<span>{fact}</span>{/each}</span>{/if}
      {#if episode.overview}<span class="about">{episode.overview}</span>{/if}
    </span>
  {/snippet}
  {#if playable}
    <a class="main" href={watchHref('series', titleId, episode.videoId)}>{@render body()}</a>
    <div class="acts">
      <Button
        size="sm"
        variant={watched ? 'ghost' : 'secondary'}
        icon={watched ? 'check-circle' : 'check'}
        aria-label={watched ? `Episode ${episode.episode}: mark as not watched` : `Episode ${episode.episode}: mark as watched`}
        tooltip={watched ? 'Mark as not watched' : undefined}
        aria-pressed={watched}
        loading={busy}
        onclick={() => onwatched(!watched)}
      >{watched ? 'Watched' : 'Mark watched'}</Button>
      <Button variant="ghost" icon="layers" label="Episode {episode.episode}: choose source" tooltip="Choose source" onclick={onsources} />
    </div>
  {:else}
    <div class="main">{@render body()}</div>
  {/if}
</li>

<style>
  li {
    display: flex;
    align-items: flex-start;
    gap: var(--space-3);
    padding: var(--space-4) 0;
    border-top: 1px solid var(--line);
  }
  .main {
    display: grid;
    grid-template-columns: 208px minmax(0, 1fr);
    gap: var(--space-4);
    /* The buttons stand next to the text, not at the far edge of a wide screen. */
    flex: 0 1 900px;
    min-width: 0;
    color: var(--ink);
    text-decoration: none;
    border-radius: var(--radius-md);
  }
  .picture {
    position: relative;
    display: block;
    align-self: start;
  }
  a.main:hover .picture :global(.ac-edge::after) {
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ink) 60%, transparent);
  }
  .is-soon .picture {
    opacity: 0.5;
  }
  .text {
    min-width: 0;
  }
  .name,
  .facts,
  .about {
    display: block;
  }
  .name {
    font-size: 15px;
    line-height: 22px;
    font-weight: 600;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--space-4);
    font-size: 13px;
    line-height: 20px;
    color: var(--ink-muted);
  }
  .about {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    margin-top: var(--space-1);
    max-width: 72ch;
    overflow: hidden;
    color: var(--ink-muted);
  }
  .acts {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    flex: none;
  }
  @media (max-width: 720px) {
    li {
      --still-small: 136px;
      flex-wrap: wrap;
      gap: 0;
    }
    .main {
      grid-template-columns: var(--still-small) minmax(0, 1fr);
      gap: var(--space-3);
      flex-basis: 100%;
    }
    .about {
      grid-column: 1 / -1;
    }
    .acts {
      /* Under the text, level with it. */
      margin: var(--space-1) 0 calc(var(--space-2) * -1) calc(var(--still-small) + var(--space-3));
    }
  }
</style>
