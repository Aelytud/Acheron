<script lang="ts">
  import { Button, ConfirmDialog, EmptyState, ErrorState, errorMessage, pushToast } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { personalApi } from '$lib/api/personal.js';
  import Banner from '$lib/components/Banner.svelte';
  import HomeSkeleton from '$lib/components/HomeSkeleton.svelte';
  import MediaRow from '$lib/components/MediaRow.svelte';
  import PosterCard from '$lib/components/PosterCard.svelte';
  import ProgressCard from '$lib/components/ProgressCard.svelte';
  import StaleNote from '$lib/components/StaleNote.svelte';
  import { isRecommended, rowHref } from '$lib/links.js';
  import { catalogs, home, loadCatalogs, loadHome } from '$lib/state/browse.svelte.js';
  import { rights } from '$lib/state/rights.svelte.js';
  import type { HomeRow, Progress, TitleSummary } from '$lib/types/media.js';

  onMount(() => {
    void loadHome();
    if (!catalogs.data) void loadCatalogs();
  });

  const heroes = $derived(home.data?.heroes ?? []);
  /** Taken out of "Continue watching" on this visit; a refresh still on its way does not bring them back. */
  let removed = $state.raw<ReadonlySet<string>>(new Set());
  const rows = $derived(
    (home.data?.rows ?? [])
      .map((r) => ({ ...r, progress: r.progress.filter((p) => !removed.has(p.titleId)) }))
      .filter((r) => (r.style === 'progress' ? r.progress : r.items).length > 0)
  );
  const started = (title: TitleSummary): Progress | undefined =>
    rows.flatMap((r) => r.progress).find((p) => p.titleId === title.id && p.kind === title.kind && !p.watched && p.positionSecs > 0);

  function moreHref(row: HomeRow): string | undefined {
    if (row.id === 'watchlist') return '/list';
    if (row.id === 'continue') return '/history';
    if (isRecommended(row.id)) return rowHref(row.id);
    const kind = catalogs.data?.find((c) => c.id === row.catalogId)?.kind;
    if (!row.catalogId || !kind) return undefined;
    return `/${kind === 'movie' ? 'movies' : 'series'}?catalog=${encodeURIComponent(row.catalogId)}`;
  }

  let removing = $state.raw<Progress | null>(null);
  /** The dialog keeps its text while it fades out. */
  let asked = $state('');
  function ask(entry: Progress): void {
    removing = entry;
    asked = entry.name;
  }
  async function remove({ titleId, name }: Progress): Promise<void> {
    removing = null;
    removed = new Set([...removed, titleId]);
    try {
      await personalApi.hideFromContinue(titleId);
      // The page is kept for the next visit, where the title may be back after watching it again.
      if (home.data) {
        const without = (r: HomeRow): HomeRow => ({ ...r, progress: r.progress.filter((p) => p.titleId !== titleId) });
        home.data = { ...home.data, rows: home.data.rows.map(without) };
      }
    } catch (err) {
      removed = new Set([...removed].filter((id) => id !== titleId));
      pushToast({ title: `Could not remove ${name}`, description: errorMessage(err), tone: 'danger' });
    }
  }
</script>

<h1 class="sr">Home</h1>

{#if home.loading}
  <div class="page"><HomeSkeleton /></div>
{:else if !home.data}
  <div class="page is-alone">
    <ErrorState title="Could not load the start page" description={home.error ?? undefined} onretry={() => void loadHome()} />
  </div>
{:else}
  <div class="page">
    {#if home.error}
      <div class="note"><StaleNote message={home.error} busy={home.busy} onretry={() => void loadHome()} /></div>
    {/if}
    {#if heroes.length}<Banner titles={heroes} {started} />{/if}

    {#each rows as row (row.id)}
      {#if row.style === 'progress'}
        <MediaRow title={row.title} items={row.progress} key={(p) => `${p.titleId}/${p.videoId}`} moreHref={moreHref(row)} wide>
          {#snippet card(entry)}<ProgressCard {entry} onremove={ask} />{/snippet}
        </MediaRow>
      {:else}
        <MediaRow title={row.title} note={row.note} items={row.items} key={(t) => `${t.kind}/${t.id}`} moreHref={moreHref(row)}>
          {#snippet card(title)}<PosterCard {title} />{/snippet}
        </MediaRow>
      {/if}
    {:else}
      {#if !heroes.length}
        <div class="is-alone"><EmptyState title="Nothing to show yet" description={rights.catalog ? 'No catalog answered and the library is empty. Whoever runs this server can check the metadata addons and the library.' : 'New videos show up here by themselves.'}>
          {#snippet action()}<Button icon="refresh" loading={home.busy} onclick={() => void loadHome()}>Look again</Button>{/snippet}
        </EmptyState></div>
      {/if}
    {/each}
  </div>
{/if}

<ConfirmDialog
  open={removing !== null}
  title="Do you really want to remove {asked}?"
  description="It leaves this row until you watch it again. Your place stays in the history."
  confirmLabel="Remove"
  tone="danger"
  onclose={() => (removing = null)}
  onconfirm={() => removing && void remove(removing)}
/>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--space-8);
  }
  .is-alone {
    padding: var(--space-8) var(--s-gutter) 0;
  }
  .note {
    padding: var(--space-4) var(--s-gutter) 0;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
