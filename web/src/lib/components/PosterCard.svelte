<script lang="ts">
  import { yearText } from '$lib/format.js';
  import { titleHref } from '$lib/links.js';
  import type { TitleSummary } from '$lib/types/media.js';
  import Artwork from './Artwork.svelte';

  interface Props {
    title: TitleSummary;
    eager?: boolean;
    /** Says movie or series, where both are mixed. */
    showKind?: boolean;
  }
  let { title, eager, showKind = false }: Props = $props();
</script>

<a href={titleHref(title.kind, title.id)}>
  <Artwork src={title.poster} title={title.name} {eager} />
  <span class="name">{title.name}</span>
  <span class="year">{[showKind ? (title.kind === 'series' ? 'Series' : title.id.startsWith('local:') ? 'Video' : 'Movie') : null, yearText(title.year)].filter(Boolean).join(' · ')}</span>
</a>

<style>
  a {
    display: block;
    min-width: 0;
    color: var(--ink);
    text-decoration: none;
    border-radius: var(--radius-md);
  }
  .name,
  .year {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    margin-top: var(--space-2);
    font-weight: 500;
  }
  .year {
    min-height: 18px;
    font-size: 13px;
    line-height: 18px;
    color: var(--ink-muted);
  }
</style>
