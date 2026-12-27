<script lang="ts">
  import { page } from '$app/state';
  import { EmptyState, ErrorState } from '@aelytud/kronos-ui';
  import { tiersApi } from '$lib/api/tiers.js';
  import PosterGrid from '$lib/components/PosterGrid.svelte';
  import TierBoard from '$lib/components/TierBoard.svelte';
  import { Resource } from '$lib/state/resource.svelte.js';
  import { rights } from '$lib/state/rights.svelte.js';
  import type { TierTitle } from '$lib/types/tiers.js';

  const list = new Resource<{ name: string; titles: TierTitle[] }>();
  const id = $derived(page.params.id ?? '');
  const load = (): Promise<void> => list.load(() => tiersApi.shared(id));
  $effect(() => {
    void id;
    void load();
  });
  const heading = $derived(list.data?.name ? `Tier list of ${list.data.name}` : 'Tier list');
</script>

<svelte:head><title>{heading}, Acheron</title></svelte:head>

<div class="page">
  <h1 class="u-page-title">{heading}</h1>
  {#if list.loading}
    <PosterGrid titles={[]} pending={6} />
  {:else if list.data}
    <TierBoard titles={list.data.titles} linked={rights.catalog} />
  {:else if list.code === 'not_found'}
    <EmptyState align="start" title="This list is no longer shared" description="Ask the person who sent you the link for a new one." />
  {:else}
    <ErrorState title="Could not load the tier list" description={list.error ?? undefined} onretry={() => void load()} />
  {/if}
</div>

<style>
  .page { display: flex; flex-direction: column; gap: var(--space-6); padding: var(--space-8) var(--s-gutter) 0; }
</style>
