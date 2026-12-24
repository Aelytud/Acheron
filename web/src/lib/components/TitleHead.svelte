<script lang="ts">
  import { yearText } from '$lib/format.js';
  import type { TitleSummary } from '$lib/types/media.js';

  interface Props {
    title: TitleSummary;
    /** After year and rating, e.g. the running time. */
    facts?: (string | null)[];
    level?: 1 | 2;
  }
  let { title, facts = [], level = 1 }: Props = $props();

  let brokenLogo = $state<string | null>(null);
  const line = $derived(
    [
      yearText(title.year),
      ...facts,
      title.genres.slice(0, 3).join(', '),
      title.rating ? `Rated ${title.rating.toFixed(1)} of 10` : null
    ].filter((f): f is string => Boolean(f))
  );
</script>

<svelte:element this={`h${level}`} class="name">
  {#if title.logo && title.logo !== brokenLogo}
    <img src={title.logo} alt={title.name} referrerpolicy="no-referrer" draggable="false" onerror={() => (brokenLogo = title.logo)} />
  {:else}
    {title.name}
  {/if}
</svelte:element>
<ul class="facts">{#each line as fact (fact)}<li>{fact}</li>{/each}</ul>

<style>
  .name {
    display: flex;
    align-items: flex-end;
    margin: 0;
    min-height: 88px;
    font-size: clamp(28px, 3.4vw, 44px);
    line-height: 1.12;
    font-weight: 600;
    letter-spacing: -0.02em;
    text-wrap: balance;
  }
  img {
    display: block;
    max-width: min(380px, 78%);
    max-height: 136px;
    object-fit: contain;
    object-position: left bottom;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--space-4);
    margin: var(--space-4) 0 0;
    padding: 0;
    list-style: none;
    font-weight: 500;
  }
  @media (max-width: 720px) {
    .name {
      min-height: 56px;
    }
    img {
      max-height: 88px;
    }
  }
</style>
