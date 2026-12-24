<script lang="ts">
  import { Button } from '@aelytud/kronos-ui';
  import { episodeLine, minutes } from '$lib/format.js';
  import { watchHref } from '$lib/links.js';
  import type { Progress } from '$lib/types/media.js';
  import Artwork from './Artwork.svelte';
  import WatchBar from './WatchBar.svelte';

  interface Props {
    entry: Progress;
    onremove: (entry: Progress) => void;
  }
  let { entry, onremove }: Props = $props();

  const left = $derived(entry.durationSecs - entry.positionSecs);
  const second = $derived(
    [
      episodeLine(entry.season, entry.episode, entry.episodeName),
      entry.positionSecs > 0 && left > 0 ? `${minutes(left)} left` : ''
    ]
      .filter(Boolean)
      .join('. ')
  );
</script>

<div class="card">
  <a href={watchHref(entry.kind, entry.titleId, entry.videoId)} aria-label="Resume {entry.name}{second ? `, ${second}` : ''}">
    <span class="picture">
      <Artwork src={entry.background ?? entry.poster} title={entry.name} ratio="wide" />
      <WatchBar position={entry.positionSecs} duration={entry.durationSecs} />
    </span>
    <span class="name">{entry.name}</span>
    <span class="second">{second}</span>
  </a>
  <div class="remove">
    <Button size="sm" icon="x" label="Remove {entry.name}" tooltip={false} onclick={() => onremove(entry)} />
  </div>
</div>

<style>
  .card {
    position: relative;
    min-width: 0;
  }
  a {
    display: block;
    color: var(--ink);
    text-decoration: none;
    border-radius: var(--radius-md);
  }
  .picture {
    position: relative;
    display: block;
  }
  a:hover .picture :global(.ac-edge::after) {
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ink) 60%, transparent);
  }
  .name,
  .second {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    margin-top: var(--space-2);
    font-weight: 500;
  }
  .second {
    min-height: 18px;
    font-size: 13px;
    line-height: 18px;
    color: var(--ink-muted);
  }
  .remove {
    position: absolute;
    top: var(--space-2);
    right: var(--space-2);
  }
  @media (hover: hover) {
    .remove {
      opacity: 0;
    }
    .card:hover .remove,
    .card:focus-within .remove {
      opacity: 1;
    }
  }
</style>
