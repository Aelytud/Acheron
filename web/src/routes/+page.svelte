<script lang="ts">
  import { Button, EmptyState, ErrorState, errorMessage, pushToast } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { personalApi } from '$lib/api/personal.js';
  import Backdrop from '$lib/components/Backdrop.svelte';
  import HomeSkeleton from '$lib/components/HomeSkeleton.svelte';
  import MediaRow from '$lib/components/MediaRow.svelte';
  import PosterCard from '$lib/components/PosterCard.svelte';
  import ProgressCard from '$lib/components/ProgressCard.svelte';
  import StaleNote from '$lib/components/StaleNote.svelte';
  import TitleHead from '$lib/components/TitleHead.svelte';
  import { titleHref, watchHref } from '$lib/links.js';
  import { catalogs, home, loadCatalogs, loadHome } from '$lib/state/browse.svelte.js';
  import type { HomeRow, Progress } from '$lib/types/media.js';

  onMount(() => {
    void loadHome();
    if (!catalogs.data) void loadCatalogs();
  });

  const hero = $derived(home.data?.hero ?? null);
  /** Taken out of "Continue watching" on this visit; a refresh still on its way does not bring them back. */
  let removed = $state.raw<ReadonlySet<string>>(new Set());
  const rows = $derived(
    (home.data?.rows ?? [])
      .map((r) => ({ ...r, progress: r.progress.filter((p) => !removed.has(p.titleId)) }))
      .filter((r) => (r.style === 'progress' ? r.progress : r.items).length > 0)
  );
  const started = $derived(
    hero && rows.flatMap((r) => r.progress).find((p) => p.titleId === hero.id && p.kind === hero.kind && !p.watched && p.positionSecs > 0)
  );

  function moreHref(row: HomeRow): string | undefined {
    if (row.id === 'watchlist') return '/list';
    if (row.id === 'continue') return '/history';
    const kind = catalogs.data?.find((c) => c.id === row.catalogId)?.kind;
    if (!row.catalogId || !kind) return undefined;
    return `/${kind === 'movie' ? 'movies' : 'series'}?catalog=${encodeURIComponent(row.catalogId)}`;
  }

  async function remove({ titleId, name }: Progress): Promise<void> {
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
  <div class="page">
    <ErrorState title="Could not load the start page" description={home.error ?? undefined} onretry={() => void loadHome()} />
  </div>
{:else}
  <div class="page">
    {#if home.error}
      <div class="note"><StaleNote message={home.error} busy={home.busy} onretry={() => void loadHome()} /></div>
    {/if}
    {#if hero}
      <Backdrop src={hero.background}>
        <TitleHead title={hero} level={2} />
        {#if hero.description}<p class="about">{hero.description}</p>{/if}
        <div class="acts">
          <Button variant="primary" icon="play" href={watchHref(hero.kind, hero.id, started?.videoId)}>{started ? 'Resume' : 'Play'}</Button>
          <Button href={titleHref(hero.kind, hero.id)}>More</Button>
        </div>
      </Backdrop>
    {/if}

    {#each rows as row (row.id)}
      {#if row.style === 'progress'}
        <MediaRow title={row.title} items={row.progress} key={(p) => `${p.titleId}/${p.videoId}`} moreHref={moreHref(row)} wide>
          {#snippet card(entry)}<ProgressCard {entry} onremove={(e) => void remove(e)} />{/snippet}
        </MediaRow>
      {:else}
        <MediaRow title={row.title} items={row.items} key={(t) => `${t.kind}/${t.id}`} moreHref={moreHref(row)}>
          {#snippet card(title)}<PosterCard {title} />{/snippet}
        </MediaRow>
      {/if}
    {:else}
      {#if !hero}
        <EmptyState title="Nothing to show yet" description="No catalog answered and the library is empty. Whoever runs this server can check the metadata addons and the library folders.">
          {#snippet action()}<Button icon="refresh" loading={home.busy} onclick={() => void loadHome()}>Look again</Button>{/snippet}
        </EmptyState>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--space-8);
    padding-top: var(--space-4);
  }
  .note {
    padding: 0 var(--s-gutter);
  }
  .about {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    margin: var(--space-3) 0 0;
    max-width: 56ch;
    overflow: hidden;
    font-size: 15px;
    line-height: 22px;
  }
  .acts {
    display: flex;
    gap: var(--space-2);
    margin-top: var(--space-5);
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
