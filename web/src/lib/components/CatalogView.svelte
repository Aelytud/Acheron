<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { Button, EmptyState, ErrorState, Select } from '@aelytud/kronos-ui';
  import { onMount, untrack } from 'svelte';
  import { catalogList, catalogs, loadCatalogs } from '$lib/state/browse.svelte.js';
  import type { MediaKind } from '$lib/types/media.js';
  import PosterGrid from './PosterGrid.svelte';

  interface Props {
    kind: MediaKind;
    title: string;
  }
  let { kind, title }: Props = $props();

  onMount(() => {
    if (!catalogs.data) void loadCatalogs();
  });

  const own = $derived((catalogs.data ?? []).filter((c) => c.kind === kind));
  const catalog = $derived(own.find((c) => c.id === page.url.searchParams.get('catalog')) ?? own[0] ?? null);
  const genre = $derived.by(() => {
    const wanted = page.url.searchParams.get('genre');
    if (wanted && catalog?.genres.includes(wanted)) return wanted;
    return catalog?.genreRequired ? (catalog.genres[0] ?? null) : null;
  });
  const list = $derived(catalog ? catalogList(catalog.id, genre) : null);

  $effect(() => {
    const current = list;
    untrack(() => {
      if (current && !current.loaded) void current.more();
    });
  });

  function choose(change: Record<string, string>): void {
    const url = new URL(page.url);
    for (const [key, value] of Object.entries(change)) {
      if (value) url.searchParams.set(key, value);
      else url.searchParams.delete(key);
    }
    void goto(url, { replaceState: true, keepFocus: true, noScroll: true });
  }

  /** Loads the next page shortly before the end comes into view; the button does the same by hand. */
  function sentinel(node: HTMLElement): () => void {
    const watcher = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting) && list && !list.error) void list.more();
      },
      { rootMargin: '800px' }
    );
    watcher.observe(node);
    return () => watcher.disconnect();
  }
</script>

<svelte:head><title>{title}, Acheron</title></svelte:head>

<div class="page">
  <header>
    <h1 class="u-page-title">{title}</h1>
    {#if catalog}
      <div class="filters">
        {#if own.length > 1}
          <Select label="Catalog" value={catalog.id} options={own.map((c) => ({ value: c.id, label: c.name }))} onchange={(id) => choose({ catalog: id, genre: '' })} />
        {/if}
        {#if catalog.genres.length > 0}
          <Select
            label="Genre"
            value={genre ?? ''}
            options={[...(catalog.genreRequired ? [] : [{ value: '', label: 'All genres' }]), ...catalog.genres.map((g) => ({ value: g, label: g }))]}
            onchange={(value) => choose({ genre: value })}
          />
        {/if}
      </div>
    {/if}
  </header>

  {#if catalogs.error && !catalogs.data}
    <ErrorState title="Could not load the catalogs" description={catalogs.error} onretry={() => void loadCatalogs()} />
  {:else if catalogs.data && !list}
    <EmptyState title="No catalog for {title.toLowerCase()}" description="None of the metadata addons offers one. Search still finds titles." />
  {:else if list?.error && list.items.length === 0}
    <ErrorState title="Could not load this catalog" description={list.error} onretry={() => void list.more()} />
  {:else if list?.loaded && list.items.length === 0}
    <EmptyState title="Nothing here" description="This catalog has no titles in the chosen genre.">
      {#snippet action()}{#if genre && !catalog?.genreRequired}<Button onclick={() => choose({ genre: '' })}>Show all genres</Button>{/if}{/snippet}
    </EmptyState>
  {:else}
    <PosterGrid titles={list?.items ?? []} pending={!list || !list.loaded ? 24 : list.busy ? 12 : 0} />
    {#if list?.loaded && !list.done}
      {#key list.items.length}<div {@attach sentinel}></div>{/key}
      <div class="more">
        {#if list.error}<p role="alert">{list.error}</p>{/if}
        <Button loading={list.busy} onclick={() => void list.more()}>{list.error ? 'Try again' : 'Show more'}</Button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .page {
    padding: var(--space-8) var(--s-gutter) 0;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: var(--space-4);
    margin-bottom: var(--space-6);
  }
  .filters {
    display: flex;
    gap: var(--space-3);
  }
  .filters > :global(*) {
    width: 200px;
  }
  .more {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-3);
    margin-top: var(--space-8);
  }
  .more p {
    margin: 0;
    color: var(--ink-muted);
  }
  @media (max-width: 720px) {
    .filters {
      width: 100%;
    }
    .filters > :global(*) {
      flex: 1;
      width: auto;
      min-width: 0;
    }
  }
</style>
