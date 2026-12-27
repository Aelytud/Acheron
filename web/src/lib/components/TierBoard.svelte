<script lang="ts">
  import { Dropdown, type MenuItem } from '@aelytud/kronos-ui';
  import { titleHref } from '$lib/links.js';
  import { TIERS } from '$lib/tiers.js';
  import type { Tier, TierTitle } from '$lib/types/tiers.js';
  import Artwork from './Artwork.svelte';

  type Card = Omit<TierTitle, 'tier'>;
  interface Props {
    titles: TierTitle[];
    /** What is not placed yet. */
    open?: Card[];
    /** Without it the list can only be looked at. */
    onplace?: (title: Card, tier: Tier | null, before?: string) => void;
    /** Titles of others may not be open to the person, so they lead nowhere. */
    linked?: boolean;
  }
  let { titles, open = [], onplace, linked = false }: Props = $props();

  let dragged = $state.raw<Card | null>(null);
  let over = $state<string | null>(null);

  function drop(event: DragEvent, tier: Tier | null, before?: string): void {
    event.preventDefault();
    event.stopPropagation();
    if (dragged) onplace?.(dragged, tier, before);
    dragged = over = null;
  }
  const target = (tier: Tier | null) => ({
    ondragover: (e: DragEvent) => {
      if (!dragged) return;
      e.preventDefault();
      over = tier ?? 'open';
    },
    ondrop: (e: DragEvent) => drop(e, tier)
  });

  const menu = (title: Card, tier: Tier | null): MenuItem[] => [
    ...TIERS.map((t) => ({ label: `${t.tier}, ${t.word.toLowerCase()}`, checked: t.tier === tier, onSelect: () => onplace?.(title, t.tier) })),
    ...(tier ? [{ separator: true }, { label: 'Take out', onSelect: () => onplace?.(title, null) }] : [])
  ];
</script>

{#snippet card(title: Card, tier: Tier | null)}
  {#if onplace}
    <li class={{ 'is-dragged': dragged?.id === title.id }} ondrop={(e) => tier && drop(e, tier, title.id)}>
      <Dropdown items={menu(title, tier)}>
        {#snippet trigger({ toggle })}
          <button
            type="button"
            draggable="true"
            title={title.name}
            aria-label={tier ? `${title.name}, in ${tier}. Change` : `Place ${title.name}`}
            onclick={toggle}
            ondragstart={(e) => {
              dragged = title;
              e.dataTransfer?.setData('text/plain', title.name);
              if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
            }}
            ondragend={() => (dragged = over = null)}
          ><Artwork src={title.poster} title={title.name} /></button>
        {/snippet}
      </Dropdown>
    </li>
  {:else}
    <li title={title.name}>
      {#if linked}<a href={titleHref(title.kind, title.id)} aria-label={title.name}><Artwork src={title.poster} title={title.name} /></a>
      {:else}<span role="img" aria-label={title.name}><Artwork src={title.poster} title={title.name} /></span>{/if}
    </li>
  {/if}
{/snippet}

<div class={{ 'is-editable': onplace }}>
<div class="board">
  {#each TIERS as { tier, word } (tier)}
    <section class={{ 'is-over': over === tier }} data-tier={tier} aria-label="{tier}, {word}" {...target(tier)}>
      <h3><b>{tier}</b><span>{word}</span></h3>
      <ul>{#each titles.filter((t) => t.tier === tier) as title (title.id)}{@render card(title, tier)}{/each}</ul>
    </section>
  {/each}
</div>
{#if onplace}
  <section class={['open', { 'is-over': over === 'open' }]} aria-labelledby="open" {...target(null)}>
    <h2 class="ac-heading" id="open">Not placed yet</h2>
    {#if open.length}
      <ul>{#each open as title (title.id)}{@render card(title, null)}{/each}</ul>
    {:else}
      <p>Everything you have seen is in your list.</p>
    {/if}
  </section>
{/if}
</div>

<style>
  .board { overflow: hidden; border-radius: var(--radius-lg); background: var(--bg-100); box-shadow: inset 0 0 0 1px var(--line); }
  .board section { --hue: 25; display: grid; grid-template-columns: 96px minmax(0, 1fr); min-height: 124px; }
  .board section + section { border-top: 1px solid var(--line); }
  .board section[data-tier='A'] { --hue: 55; }
  .board section[data-tier='B'] { --hue: 95; }
  .board section[data-tier='C'] { --hue: 150; }
  .board section[data-tier='D'] { --hue: 255; }
  h3 { display: flex; flex-direction: column; align-items: center; justify-content: center; margin: 0; padding: var(--space-2); background: oklch(0.72 0.12 var(--hue)); color: black; font-weight: 400; text-align: center; }
  h3 b { font-size: 28px; line-height: 32px; font-weight: 650; }
  h3 span { font-size: 12px; line-height: 16px; }
  ul { display: flex; flex-wrap: wrap; align-content: flex-start; gap: var(--space-2); margin: 0; padding: var(--space-2); list-style: none; }
  li { width: 72px; }
  li button { display: block; width: 100%; padding: 0; border: 0; border-radius: var(--radius-md); background: none; color: inherit; font: inherit; cursor: grab; }
  li a, li > span { display: block; color: inherit; text-decoration: none; border-radius: var(--radius-md); }
  .is-dragged { opacity: 0.4; }
  .is-over { background: var(--hover); }
  .open { padding: var(--space-3); margin: 0 calc(var(--space-3) * -1); border-radius: var(--radius-lg); }
  .open ul { padding: var(--space-3) 0 0; }
  .open p { margin: var(--space-2) 0 0; color: var(--ink-muted); }
  /* What is still open stays next to the rows, so nothing has to be dragged past the edge. */
  @media (min-width: 1100px) {
    .is-editable { display: grid; grid-template-columns: minmax(0, 1fr) 344px; gap: var(--space-6); align-items: start; }
    .open { position: sticky; top: calc(var(--top-height) + var(--space-4)); max-height: calc(100dvh - var(--top-height) - var(--space-8)); margin: 0; overflow-y: auto; }
  }
  @media (max-width: 1099px) {
    .open { margin-top: var(--space-4); }
  }
  @media (max-width: 720px) {
    .board section { grid-template-columns: 56px minmax(0, 1fr); min-height: 100px; }
    h3 span { display: none; }
    li { width: 56px; }
  }
</style>
