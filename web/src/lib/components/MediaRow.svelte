<script lang="ts" generics="T">
  import { Button, dragScroll } from '@aelytud/kronos-ui';
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    /** Why the row is here. */
    note?: string | null;
    items: T[];
    key: (item: T) => string;
    card: Snippet<[T]>;
    wide?: boolean;
    moreHref?: string;
  }
  let { title, note = null, items, key, card, wide = false, moreHref }: Props = $props();

  let list = $state<HTMLUListElement | null>(null);
  let atStart = $state(true);
  let atEnd = $state(true);

  function measure(): void {
    if (!list) return;
    atStart = list.scrollLeft < 8;
    atEnd = list.scrollLeft + list.clientWidth > list.scrollWidth - 8;
  }
  $effect(() => {
    void items;
    if (!list) return;
    const watcher = new ResizeObserver(measure);
    watcher.observe(list);
    return () => watcher.disconnect();
  });

  function page(side: number): void {
    list?.scrollBy({ left: side * list.clientWidth * 0.8, behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
  }
</script>

<section aria-label={title}>
  <header>
    <h2 class="ac-heading">{title}</h2>
    {#if moreHref}<a href={moreHref} aria-label="Show all of {title}">Show all</a>{/if}
    {#if !atStart || !atEnd}
      <div class="arrows">
        <Button variant="ghost" size="sm" icon="chevron-left" label="Earlier in {title}" tooltip={false} disabled={atStart} onclick={() => page(-1)} />
        <Button variant="ghost" size="sm" icon="chevron-right" label="Later in {title}" tooltip={false} disabled={atEnd} onclick={() => page(1)} />
      </div>
    {/if}
  </header>
  {#if note}<p>{note}</p>{/if}
  <ul class={{ 'is-wide': wide }} bind:this={list} {@attach dragScroll} onscroll={measure}>
    {#each items as item (key(item))}<li>{@render card(item)}</li>{/each}
  </ul>
</section>

<style>
  header {
    display: flex;
    align-items: baseline;
    gap: var(--space-4);
    min-height: 24px;
    padding: 0 var(--s-gutter);
  }
  header a {
    font-size: 13px;
    color: var(--ink-muted);
    text-decoration: none;
  }
  header a:hover {
    color: var(--ink);
    text-decoration: underline;
  }
  p {
    margin: 0;
    padding: 0 var(--s-gutter);
    color: var(--ink-muted);
  }
  .arrows {
    display: none;
    align-self: center;
    gap: var(--space-1);
    /* Taller than the heading, but level with it. */
    margin: calc(-1 * var(--space-1)) calc(-1 * var(--space-2)) calc(-1 * var(--space-1)) auto;
  }
  @media (hover: hover) and (pointer: fine) {
    .arrows {
      display: flex;
    }
  }
  ul {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: var(--poster);
    gap: var(--space-4);
    margin: 0;
    /* Room for the focus ring, which would be cut off by the scroll container. */
    padding: var(--space-3) var(--s-gutter) var(--space-1);
    list-style: none;
    overflow-x: auto;
    overscroll-behavior-x: contain;
    scroll-snap-type: x proximity;
    scroll-padding-inline: var(--s-gutter);
    scrollbar-width: none;
  }
  ul.is-wide {
    grid-auto-columns: var(--still);
  }
  li {
    min-width: 0;
    scroll-snap-align: start;
  }
  @media (max-width: 720px) {
    ul {
      gap: var(--space-3);
    }
  }
</style>
