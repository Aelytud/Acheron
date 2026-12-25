<script lang="ts">
  import { yearText } from '$lib/format.js';
  import { readableLogo, type Logo } from '$lib/logo.js';
  import type { TitleSummary } from '$lib/types/media.js';

  interface Props {
    title: TitleSummary;
    /** After year and rating, e.g. the running time. */
    facts?: (string | null)[];
    level?: 1 | 2;
  }
  let { title, facts = [], level = 1 }: Props = $props();

  const line = $derived(
    [yearText(title.year), ...facts, title.genres.slice(0, 3).join(', '), title.rating ? `Rated ${title.rating.toFixed(1)} of 10` : null].filter(
      (f): f is string => Boolean(f)
    )
  );

  let heading = $state<HTMLElement | null>(null);
  /** `undefined` while the logo is looked at. */
  let logo = $state.raw<Logo | null | undefined>(undefined);

  $effect(() => {
    const node = heading;
    const url = title.logo;
    if (!node) return;
    let current = true;
    const look = async (): Promise<void> => {
      if (!url) {
        logo = null;
        return;
      }
      const style = getComputedStyle(node);
      const max: [number, number] = matchMedia('(max-width: 720px)').matches ? [260, 76] : [400, 116];
      const found = await readableLogo(url, style.getPropertyValue('--bg-000'), style.color, max);
      if (current) logo = found;
    };
    logo = undefined;
    void look();
    // Another theme has another page colour.
    const watcher = new MutationObserver(() => void look());
    watcher.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'class'] });
    return () => {
      current = false;
      watcher.disconnect();
    };
  });
</script>

<svelte:element this={`h${level}`} class={['name', { 'has-logo': title.logo !== null }]} bind:this={heading}>
  {#if logo}
    <img src={logo.src} width={logo.width} height={logo.height} alt={title.name} draggable="false" />
  {:else}
    <span class={{ 'is-waiting': logo === undefined && title.logo }}>{title.name}</span>
  {/if}
</svelte:element>
{#if line.length > 0}<ul class="facts">{#each line as fact (fact)}<li>{fact}</li>{/each}</ul>{/if}

<style>
  .name {
    display: flex;
    align-items: flex-end;
    margin: 0;
    font-size: clamp(30px, 3.2vw, 48px);
    line-height: 1.1;
    font-weight: 600;
    letter-spacing: -0.025em;
    text-wrap: balance;
    overflow-wrap: anywhere;
  }
  /* Room for the largest logo, so that nothing moves when it arrives. */
  .has-logo {
    min-height: 116px;
  }
  span {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
    padding-bottom: 0.08em;
  }
  .is-waiting {
    opacity: 0;
  }
  img {
    display: block;
    max-width: 100%;
    height: auto;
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
    .has-logo {
      min-height: 76px;
    }
  }
</style>
