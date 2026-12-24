<script lang="ts">
  import { replaceState } from '$app/navigation';
  import { page } from '$app/state';
  import { Button, EmptyState, ErrorState, Input, Segmented, errorMessage } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { browseApi } from '$lib/api/browse.js';
  import MediaRow from '$lib/components/MediaRow.svelte';
  import PosterCard from '$lib/components/PosterCard.svelte';
  import PosterGrid from '$lib/components/PosterGrid.svelte';
  import TopHit from '$lib/components/TopHit.svelte';
  import { catalogs, home, loadCatalogs, loadHome } from '$lib/state/browse.svelte.js';
  import { recentSearches } from '$lib/state/recent-searches.svelte.js';
  import type { MediaKind, TitleSummary } from '$lib/types/media.js';

  const DEBOUNCE_MS = 300;

  let query = $state(page.url.searchParams.get('q') ?? '');
  let results = $state.raw<TitleSummary[] | null>(null);
  /** Query the results belong to. */
  let answered = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);
  let attempt = $state(0);
  let fromLink = page.url.searchParams.has('q');

  const wanted = $derived(query.trim());

  type Filter = 'all' | MediaKind;
  let filter = $state<Filter>('all');
  const ofKind = (kind: MediaKind): number => results?.filter((t) => t.kind === kind).length ?? 0;
  const filters = $derived([
    { value: 'all', label: `All ${results?.length ?? 0}` },
    { value: 'movie', label: `Movies ${ofKind('movie')}` },
    { value: 'series', label: `Series ${ofKind('series')}` }
  ]);
  const mixed = $derived(ofKind('movie') > 0 && ofKind('series') > 0);
  const shown = $derived((results ?? []).filter((t) => !mixed || filter === 'all' || t.kind === filter));

  // Before the first letter: what others watch and the genres, instead of an empty page.
  const popular = $derived((home.data?.rows ?? []).filter((r) => r.catalogId && r.items.length).slice(0, 2));
  const genres = $derived(
    (['movie', 'series'] as const).flatMap((kind) => {
      const catalog = catalogs.data?.find((c) => c.kind === kind && c.genres.length);
      if (!catalog) return [];
      const base = `/${kind === 'movie' ? 'movies' : 'series'}?catalog=${encodeURIComponent(catalog.id)}&genre=`;
      return [{ title: kind === 'movie' ? 'Movies by genre' : 'Series by genre', items: catalog.genres.slice(0, 16).map((name) => ({ name, href: base + encodeURIComponent(name) })) }];
    })
  );

  const field = (): HTMLInputElement | null => document.querySelector<HTMLInputElement>('input[data-search]');
  onMount(() => {
    field()?.focus();
    if (!home.data) void loadHome();
    if (!catalogs.data) void loadCatalogs();
  });
  function repeat(q: string): void {
    query = q;
    field()?.focus();
  }

  $effect(() => {
    const q = wanted;
    void attempt;
    if (q.length < 2) {
      results = null;
      error = null;
      busy = false;
      return;
    }
    const abort = new AbortController();
    busy = true;
    const timer = setTimeout(
      async () => {
        const url = new URL(location.href);
        if (url.searchParams.get('q') !== q) {
          // Shareable, and still there after going back from a title.
          url.searchParams.set('q', q);
          replaceState(url, {});
        }
        try {
          results = await browseApi.search(q, abort.signal);
          answered = q;
          filter = 'all';
          error = null;
        } catch (err) {
          if (abort.signal.aborted) return;
          error = errorMessage(err);
        }
        busy = false;
      },
      fromLink ? 0 : DEBOUNCE_MS
    );
    fromLink = false;
    return () => {
      clearTimeout(timer);
      abort.abort();
    };
  });
</script>

{#snippet suggestions()}
  {#each popular as row (row.id)}
    <div class="row">
      <MediaRow title={row.title} items={row.items} key={(t) => `${t.kind}/${t.id}`}>
        {#snippet card(title)}<PosterCard {title} />{/snippet}
      </MediaRow>
    </div>
  {/each}
{/snippet}

<svelte:head><title>Search, Acheron</title></svelte:head>

<div class="page">
  <h1 class="sr">Search</h1>
  <form role="search" onsubmit={(e) => { e.preventDefault(); if (results?.length) recentSearches.add(answered); field()?.blur(); }}>
    <Input
      type="search"
      large
      icon="search"
      aria-label="Search movies and series"
      placeholder="Search movies and series"
      autocomplete="off"
      spellcheck={false}
      enterkeyhint="search"
      data-search
      bind:value={query}
    />
  </form>

  {#if wanted.length < 2}
    {#if recentSearches.list.length}
      <section class="block" aria-labelledby="recent">
        <header><h2 id="recent" class="ac-heading">Recent searches</h2><Button size="sm" variant="ghost" onclick={() => recentSearches.clear()}>Clear</Button></header>
        <div class="words">{#each recentSearches.list as q (q)}<Button size="sm" icon="clock" onclick={() => repeat(q)}>{q}</Button>{/each}</div>
      </section>
    {/if}
    {#each genres as group (group.title)}
      <section class="block" aria-label={group.title}>
        <header><h2 class="ac-heading">{group.title}</h2></header>
        <div class="words">{#each group.items as g (g.name)}<Button size="sm" href={g.href}>{g.name}</Button>{/each}</div>
      </section>
    {/each}
    {@render suggestions()}
  {:else if error}
    <div class="block"><ErrorState title="The search did not work" description={error} onretry={() => (attempt += 1)} /></div>
  {:else if results === null}
    <div class="block"><PosterGrid titles={[]} pending={12} /></div>
  {:else if results.length === 0 && !busy}
    <div class="block"><EmptyState align="start" title="No title for “{answered}”" description="Check the spelling, or try the original title. Meanwhile, this is what others watch." /></div>
    {@render suggestions()}
  {:else}
    <div class={['block', { 'is-old': busy && answered !== wanted }]}>
      <div class="bar">
        <p role="status">{results.length === 1 ? '1 title' : `${results.length} titles`} for “{answered}”</p>
        {#if mixed}<Segmented items={filters} value={filter} onchange={(v) => (filter = v as Filter)} />{/if}
      </div>
      {#if shown[0]}<TopHit title={shown[0]} onpick={() => recentSearches.add(answered)} />{/if}
      <PosterGrid titles={shown.slice(1)} showKind={mixed && filter === 'all'} onpick={() => recentSearches.add(answered)} />
    </div>
  {/if}
</div>

<style>
  .page {
    padding-top: var(--space-6);
  }
  form,
  .block {
    padding: 0 var(--s-gutter);
  }
  .block,
  .row {
    margin-top: var(--space-8);
  }
  .block header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-height: 28px;
    margin-bottom: var(--space-2);
  }
  .words {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    min-height: 36px;
    margin-bottom: var(--space-4);
  }
  .bar p {
    margin: 0;
    color: var(--ink-muted);
  }
  /* The old answer stays until the new one is there. */
  .is-old {
    opacity: 0.56;
    transition: opacity var(--dur-3) var(--ease-out) 150ms;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
