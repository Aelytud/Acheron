<script lang="ts">
  import { replaceState } from '$app/navigation';
  import { page } from '$app/state';
  import { EmptyState, ErrorState, Input, errorMessage } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { browseApi } from '$lib/api/browse.js';
  import PosterGrid from '$lib/components/PosterGrid.svelte';
  import type { TitleSummary } from '$lib/types/media.js';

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

  onMount(() => document.querySelector<HTMLInputElement>('input[data-search]')?.focus());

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

<svelte:head><title>Search, Acheron</title></svelte:head>

<div class="page">
  <h1 class="u-page-title">Search</h1>
  <form role="search" onsubmit={(e) => e.preventDefault()}>
    <Input
      type="search"
      icon="search"
      aria-label="Search films and series"
      placeholder="Film or series"
      autocomplete="off"
      spellcheck={false}
      enterkeyhint="search"
      data-search
      bind:value={query}
    />
  </form>

  <p class="state" role="status">
    {#if results && results.length > 0 && !error}
      {results.length === 1 ? '1 title' : `${results.length} titles`} for “{answered}”{busy ? ', searching again' : ''}
    {/if}
  </p>

  {#if wanted.length < 2}
    <EmptyState align="start" title="What do you want to watch?" description="Type at least two letters. Titles of your own library come first." />
  {:else if error}
    <ErrorState title="The search did not work" description={error} onretry={() => (attempt += 1)} />
  {:else if results === null}
    <PosterGrid titles={[]} pending={12} />
  {:else if results.length === 0 && !busy}
    <EmptyState align="start" title="No title for “{answered}”" description="Check the spelling, or try the original title." />
  {:else}
    <PosterGrid titles={results} />
  {/if}
</div>

<style>
  .page {
    padding: var(--space-8) var(--s-gutter) 0;
  }
  form {
    max-width: 560px;
    margin-top: var(--space-4);
  }
  .state {
    min-height: 20px;
    margin: var(--space-3) 0 var(--space-5);
    color: var(--ink-muted);
  }
</style>
