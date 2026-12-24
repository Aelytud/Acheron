<script lang="ts">
  import { page } from '$app/state';
  import { Button, EmptyState, ErrorState } from '@aelytud/kronos-ui';
  import { untrack } from 'svelte';
  import { browseApi } from '$lib/api/browse.js';
  import PosterGrid from '$lib/components/PosterGrid.svelte';
  import StaleNote from '$lib/components/StaleNote.svelte';
  import { Resource } from '$lib/state/resource.svelte.js';
  import type { HomeRow } from '$lib/types/media.js';

  const id = $derived(page.params.id ?? '');
  const row = new Resource<HomeRow>();
  const load = (): Promise<void> => row.load(() => browseApi.row(id));
  $effect(() => {
    void id;
    untrack(() => {
      row.reset();
      void load();
    });
  });
</script>

<svelte:head><title>{row.data?.title ?? 'More'}, Acheron</title></svelte:head>

<div class="page">
  {#if row.data}
    <header>
      <h1 class="u-page-title">{row.data.title}</h1>
      {#if row.data.note}<p>{row.data.note}</p>{/if}
    </header>
    {#if row.error}<StaleNote message={row.error} busy={row.busy} onretry={() => void load()} />{/if}
    <PosterGrid titles={row.data.items} showKind />
  {:else if row.code === 'not_found'}
    <EmptyState title="This row is gone" description="Rows change with what you watch.">
      {#snippet action()}<Button href="/">Go to the start page</Button>{/snippet}
    </EmptyState>
  {:else if row.error}
    <ErrorState title="Could not load these titles" description={row.error} onretry={() => void load()} />
  {:else}
    <PosterGrid titles={[]} pending={24} />
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
    padding: var(--space-8) var(--s-gutter) 0;
  }
  header p {
    margin: var(--space-1) 0 0;
    color: var(--ink-muted);
  }
</style>
