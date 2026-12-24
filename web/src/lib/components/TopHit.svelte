<script lang="ts">
  import { Button } from '@aelytud/kronos-ui';
  import { yearText } from '$lib/format.js';
  import { titleHref, watchHref } from '$lib/links.js';
  import type { TitleSummary } from '$lib/types/media.js';
  import Artwork from './Artwork.svelte';

  interface Props {
    title: TitleSummary;
    onpick: () => void;
  }
  let { title, onpick }: Props = $props();
  const href = $derived(titleHref(title.kind, title.id));
  const facts = $derived(
    [title.kind === 'series' ? 'Series' : 'Movie', yearText(title.year), title.genres.slice(0, 3).join(', '), title.rating ? `Rated ${title.rating.toFixed(1)} of 10` : null].filter(Boolean)
  );
</script>

<!-- The best match, large enough to go on without opening it first. -->
<article onclickcapture={onpick}>
  <a class="art" {href} tabindex="-1" aria-hidden="true"><Artwork src={title.background ?? title.poster} title={title.name} ratio="wide" eager /></a>
  <div class="text">
    <h2><a {href}>{title.name}</a></h2>
    <p class="facts">{facts.join(' · ')}</p>
    {#if title.description}<p class="about">{title.description}</p>{/if}
    <div class="acts">
      <Button variant="primary" icon="play" href={watchHref(title.kind, title.id)}>Play</Button>
      <Button {href}>More</Button>
    </div>
  </div>
</article>

<style>
  article {
    display: grid;
    grid-template-columns: minmax(0, 420px) minmax(0, 1fr);
    align-items: center;
    gap: var(--space-6);
    margin-bottom: var(--space-8);
  }
  .art {
    display: block;
    border-radius: var(--radius-md);
  }
  h2 {
    margin: 0;
    font-size: 24px;
    line-height: 32px;
    font-weight: 600;
    letter-spacing: -0.01em;
    text-wrap: balance;
  }
  h2 a {
    color: inherit;
    text-decoration: none;
  }
  h2 a:hover {
    text-decoration: underline;
    text-underline-offset: 4px;
  }
  .facts {
    margin: var(--space-1) 0 0;
    color: var(--ink-muted);
  }
  .about {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    margin: var(--space-3) 0 0;
    max-width: 64ch;
    overflow: hidden;
    font-size: 15px;
    line-height: 22px;
  }
  .acts {
    display: flex;
    gap: var(--space-2);
    margin-top: var(--space-4);
  }
  @media (max-width: 720px) {
    article {
      grid-template-columns: minmax(0, 1fr);
      gap: var(--space-4);
    }
  }
</style>
