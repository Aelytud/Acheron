<script lang="ts">
  import { Button, Skeleton } from '@aelytud/kronos-ui';
  import { untrack } from 'svelte';
  import { browseApi } from '$lib/api/browse.js';
  import { isRecommended, rowHref } from '$lib/links.js';
  import { Resource } from '$lib/state/resource.svelte.js';
  import type { HomeRow, MediaKind } from '$lib/types/media.js';
  import MediaRow from './MediaRow.svelte';
  import PosterCard from './PosterCard.svelte';

  interface Props {
    kind: MediaKind;
    id: string;
  }
  let { kind, id }: Props = $props();

  const rows = new Resource<HomeRow[]>();
  const load = (): Promise<void> => rows.load(() => browseApi.related(kind, id));
  $effect(() => {
    void [kind, id];
    untrack(() => {
      rows.reset();
      void load();
    });
  });
  /** A row of the server ends after so many titles; only then there is more to show. */
  const FULL = 20;
</script>

{#if rows.data}
  {#each rows.data as row (row.id)}
    <MediaRow title={row.title} note={row.note} items={row.items} key={(t) => `${t.kind}/${t.id}`} moreHref={isRecommended(row.id) && row.items.length >= FULL ? rowHref(row.id) : undefined}>
      {#snippet card(title)}<PosterCard {title} showKind />{/snippet}
    </MediaRow>
  {/each}
{:else if rows.error}
  <p>Similar titles could not be loaded. <Button size="sm" loading={rows.busy} onclick={() => void load()}>Try again</Button></p>
{:else}
  <div aria-busy="true" aria-label="Loading">
    <div class="head"><Skeleton width={160} height={20} /></div>
    <div class="row">{#each { length: 12 } as _, i (i)}<div class="card"><Skeleton shape="block" height="auto" /><Skeleton width="70%" /></div>{/each}</div>
  </div>
{/if}

<style>
  p {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
    margin: 0;
    padding: 0 var(--s-gutter);
    color: var(--ink-muted);
  }
  .head {
    display: flex;
    align-items: center;
    height: 24px;
    padding: 0 var(--s-gutter);
  }
  .row {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: var(--poster);
    gap: var(--space-4);
    padding: var(--space-3) var(--s-gutter) var(--space-1);
    overflow: hidden;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-height: calc(var(--poster) * 1.5 + 48px);
  }
  .card > :global(:first-child) {
    aspect-ratio: 2 / 3;
    border-radius: var(--radius-md);
  }
</style>
