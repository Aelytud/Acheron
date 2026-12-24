<script lang="ts" module>
  import { Resource } from '$lib/state/resource.svelte.js';
  import type { WatchlistEntry } from '$lib/types/media.js';

  // Kept for the visit, so going back from a title finds the list at the same place.
  const list = new Resource<WatchlistEntry[]>();
</script>

<script lang="ts">
  import { Button, EmptyState, ErrorState, errorMessage, pushToast, pushUndo } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { personalApi } from '$lib/api/personal.js';
  import PosterCard from '$lib/components/PosterCard.svelte';
  import PosterGrid from '$lib/components/PosterGrid.svelte';
  import StaleNote from '$lib/components/StaleNote.svelte';

  const load = (): Promise<void> => list.load(personalApi.watchlist);
  onMount(() => void load());

  const entries = $derived(list.data ?? []);

  async function remove({ title }: WatchlistEntry): Promise<void> {
    try {
      await personalApi.removeFromWatchlist(title.kind, title.id);
      list.data = entries.filter((e) => e.title.id !== title.id);
      pushUndo(`${title.name} removed from your list`, () => void restore(title.kind, title.id));
    } catch (err) {
      pushToast({ title: 'Could not remove it', description: errorMessage(err), tone: 'danger' });
    }
  }

  async function restore(...title: Parameters<typeof personalApi.addToWatchlist>): Promise<void> {
    try {
      await personalApi.addToWatchlist(...title);
      await load();
    } catch (err) {
      pushToast({ title: 'Could not add it again', description: errorMessage(err), tone: 'danger' });
    }
  }
</script>

<svelte:head><title>My list, Acheron</title></svelte:head>

<div class="page">
  <h1 class="u-page-title">My list</h1>
  {#if list.loading}
    <PosterGrid titles={[]} pending={12} />
  {:else if !list.data}
    <ErrorState title="Could not load your list" description={list.error ?? undefined} onretry={() => void load()} />
  {:else}
    {#if list.error}<StaleNote message={list.error} busy={list.busy} onretry={() => void load()} />{/if}
    {#if entries.length === 0}
      <EmptyState align="start" title="Your list is empty" description="Add films and series with the button My list on their page.">
        {#snippet action()}<Button href="/movies">Browse movies</Button>{/snippet}
      </EmptyState>
    {:else}
      <ul>
        {#each entries as entry (`${entry.title.kind}/${entry.title.id}`)}
          <li>
            <PosterCard title={entry.title} />
            <div class="remove"><Button size="sm" icon="x" label="Remove {entry.title.name} from your list" tooltip={false} onclick={() => void remove(entry)} /></div>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    padding: var(--space-8) var(--s-gutter) 0;
  }
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(var(--poster), 30%), 1fr));
    gap: var(--space-6) var(--space-4);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    position: relative;
    min-width: 0;
  }
  .remove {
    position: absolute;
    top: var(--space-2);
    right: var(--space-2);
  }
  @media (hover: hover) {
    .remove {
      opacity: 0;
    }
    li:hover .remove,
    li:focus-within .remove {
      opacity: 1;
    }
  }
  @media (max-width: 720px) {
    ul {
      gap: var(--space-5) var(--space-3);
    }
  }
</style>
