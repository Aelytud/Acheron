<script lang="ts">
  import { Skeleton } from '@aelytud/kronos-ui';
  import type { TitleSummary } from '$lib/types/media.js';
  import PosterCard from './PosterCard.svelte';

  interface Props {
    titles: TitleSummary[];
    /** Placeholder cards after the titles. */
    pending?: number;
    showKind?: boolean;
    onpick?: (title: TitleSummary) => void;
  }
  let { titles, pending = 0, showKind = false, onpick }: Props = $props();
</script>

<ul aria-busy={pending > 0}>
  {#each titles as title, i (`${title.kind}/${title.id}`)}
    <li onclickcapture={() => onpick?.(title)}><PosterCard {title} {showKind} eager={i < 6} /></li>
  {/each}
  {#each { length: pending } as _, i (i)}
    <li class="ghost" aria-hidden="true"><Skeleton shape="block" height="auto" /><Skeleton width="70%" /></li>
  {/each}
</ul>

<style>
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(var(--poster), 30%), 1fr));
    gap: var(--space-6) var(--space-4);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    min-width: 0;
  }
  .ghost {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding-bottom: var(--space-5);
  }
  .ghost > :global(:first-child) {
    aspect-ratio: 2 / 3;
    border-radius: var(--radius-md);
  }
  @media (max-width: 720px) {
    ul {
      gap: var(--space-5) var(--space-3);
    }
  }
</style>
