<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { Button, EmptyState, ErrorState, Input, Segmented, Status, Table, errorMessage, pushToast, type TableColumn } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { libraryApi } from '$lib/api/library.js';
  import { systemApi } from '$lib/api/system.js';
  import PosterGrid from '$lib/components/PosterGrid.svelte';
  import MatchDialog from '$lib/components/MatchDialog.svelte';
  import ScanLine from '$lib/components/ScanLine.svelte';
  import TitleEditor from '$lib/components/TitleEditor.svelte';
  import StaleNote from '$lib/components/StaleNote.svelte';
  import { clock, episodeCode, fileSize, languageName } from '$lib/format.js';
  import { titleHref, watchHref } from '$lib/links.js';
  import { pollVisible } from '$lib/poll.js';
  import { Resource } from '$lib/state/resource.svelte.js';
  import { rights } from '$lib/state/rights.svelte.js';
  import { session } from '$lib/state/session.svelte.js';
  import type { LibraryFile, LibraryFilter, ScanStatus } from '$lib/types/library.js';
  import type { TitleSummary } from '$lib/types/media.js';
  import type { Instance } from '$lib/types/system.js';

  const mayRead = $derived(rights.library);
  const mayManage = $derived(session.can('library.manage'));

  const files = new Resource<LibraryFile[]>();
  const scan = new Resource<ScanStatus>();
  const instance = new Resource<Instance>();
  const load = (): Promise<void> => files.load(() => libraryApi.files('all'));

  onMount(() => {
    if (!mayRead) return;
    void load();
    void instance.load(systemApi.instance);
    // Who sees only a folder is not told about the whole library.
    if (session.can('library.read')) return pollVisible(refreshScan, 5000);
  });

  async function refreshScan(): Promise<void> {
    const wasRunning = scan.data?.running ?? false;
    await scan.load(libraryApi.scanStatus);
    if (wasRunning && scan.data && !scan.data.running) await load();
  }

  let starting = $state(false);
  async function start(): Promise<void> {
    starting = true;
    try {
      await libraryApi.startScan();
      await refreshScan();
    } catch (err) {
      pushToast({ title: 'Could not start the scan', description: errorMessage(err), tone: 'danger' });
    } finally {
      starting = false;
    }
  }

  const FILTERS: LibraryFilter[] = ['all', 'matched', 'unmatched'];
  const filter = $derived(FILTERS.find((f) => f === page.url.searchParams.get('state')) ?? 'all');
  function setFilter(value: string): void {
    void goto(value === 'all' ? '/library?view=files' : `/library?state=${value}`, { replaceState: true, keepFocus: true, noScroll: true });
  }

  /** Films to look at, or files to look after. */
  const view = $derived(page.url.searchParams.get('view') === 'files' || filter !== 'all' ? 'files' : 'titles');
  const setView = (to: string): void => void goto(to === 'files' ? '/library?view=files' : '/library', { replaceState: true, keepFocus: true, noScroll: true });

  let text = $state('');
  const all = $derived(files.data ?? []);
  const rows = $derived.by(() => {
    const q = text.trim().toLowerCase();
    return all.filter(
      (f) =>
        (filter === 'all' || (filter === 'matched') === (f.titleId !== null)) &&
        (!q || `${f.titleName ?? ''} ${f.path}`.toLowerCase().includes(q))
    );
  });
  const idOf = (f: LibraryFile): string => f.titleId ?? `local:${f.id}`;
  /** One card for a series, the last addition first. */
  const titles = $derived.by(() => {
    const found = new Map<string, TitleSummary>();
    for (const f of [...rows].sort((a, b) => b.addedAt.localeCompare(a.addedAt))) {
      const id = idOf(f);
      if (found.has(id)) continue;
      found.set(id, {
        id, kind: f.kind, name: f.titleName ?? f.parsedName, year: f.parsedYear ? String(f.parsedYear) : null, poster: f.titlePoster,
        background: null, logo: null, description: null, rating: null, genres: []
      });
    }
    return [...found.values()];
  });
  const unmatched = $derived(all.filter((f) => f.titleId === null).length);

  let matching = $state<LibraryFile | null>(null);

  let editing = $state<LibraryFile | null>(null);

  function saved(file: LibraryFile): void {
    files.data = all.map((f) => (f.id === file.id ? file : f));
    matching = null;
    pushToast({ title: file.titleName ? `Matched with ${file.titleName}` : 'Match removed', tone: 'success' });
  }

  const columns: TableColumn<LibraryFile>[] = [
    { key: 'title', label: 'Title', render: titleCell, sortable: true, sortValue: (f) => (f.titleName ?? f.parsedName).toLowerCase() },
    { key: 'match', label: 'Match', render: matchCell, sortable: true, sortValue: (f) => (f.titleId ? 1 : 0) },
    { key: 'path', label: 'File', truncate: true, optional: true, text: (f) => `${f.folder}/${f.path}` },
    { key: 'duration', label: 'Length', num: true, optional: true, text: (f) => (f.durationSecs ? clock(f.durationSecs) : '') },
    { key: 'picture', label: 'Picture', optional: true, text: (f) => [f.resolution, f.videoCodec?.toUpperCase()].filter(Boolean).join(' ') },
    { key: 'audio', label: 'Audio', optional: true, text: (f) => f.audioLanguages.map(languageName).join(', ') },
    { key: 'size', label: 'Size', num: true, sortable: true, sortValue: (f) => f.sizeBytes, text: (f) => fileSize(f.sizeBytes) }
  ];
</script>

<svelte:head><title>Library, Acheron</title></svelte:head>

{#snippet titleCell(f: LibraryFile)}
  <a class="u-name title" href={titleHref(f.kind, idOf(f))}>{f.titleName ?? f.parsedName}{#if f.kind === 'series'}<span>{episodeCode(f.season, f.episode)}</span>{/if}</a>
{/snippet}
{#snippet matchCell(f: LibraryFile)}
  <Status tone={f.titleId ? undefined : 'warning'}>{f.titleId ? (f.matchLocked ? 'Set by hand' : 'Matched') : 'No match'}</Status>
{/snippet}
{#snippet actions(f: LibraryFile)}
  <div class="acts">
    {#if f.kind === 'movie' || !f.titleId}<Button variant="ghost" size="sm" icon="play" label="Play {f.titleName ?? f.parsedName}" tooltip="Play" href={watchHref(f.kind, idOf(f))} />{/if}
    {#if mayManage}<Button variant="ghost" size="sm" icon="link" label="Change the match of {f.path}" tooltip="Change match" onclick={() => (matching = f)} />
      <Button variant="ghost" size="sm" icon="pencil" label="Edit {f.titleName ?? f.parsedName}" tooltip="Edit details and pictures" onclick={() => (editing = f)} />{/if}
  </div>
{/snippet}
{#snippet empty()}
  {#if all.length > 0}
    <EmptyState align="start" title="No file matches" description="Change the filter or the search text." />
  {:else}
    <EmptyState align="start" title="No files yet" description={mayManage ? 'Scan the library after adding films or series to it.' : 'New videos show up here by themselves.'} />
  {/if}
{/snippet}

<div class="page">
  <header>
    <div>
      <h1 class="u-page-title">Library</h1>
      {#if scan.data}<ScanLine scan={scan.data} />{:else if scan.error}<p class="quiet">The state of the scan is not known: {scan.error}</p>{/if}
    </div>
    {#if mayManage && instance.data?.libraryConfigured !== false}
      <Button icon="refresh" loading={starting || scan.data?.running} onclick={() => void start()}>Scan library</Button>
    {/if}
  </header>

  {#if !mayRead}
    <EmptyState align="start" title="You cannot see the library" description="Your access group does not include it. Ask whoever runs this server." />
  {:else if instance.data?.libraryConfigured === false}
    <EmptyState align="start" title="No library is set up" description="Add folders or a Seafile library with films and series to the configuration of the server, then scan them here." />
  {:else if files.error && !files.data}
    <ErrorState title="Could not load the library" description={files.error} onretry={() => void load()} />
  {:else}
    {#if files.error}<StaleNote message={files.error} busy={files.busy} onretry={() => void load()} />{/if}
    <div class="tools">
      <Segmented value={view} items={[{ value: 'titles', label: 'Titles' }, { value: 'files', label: 'Files' }]} onchange={setView} />
      {#if view === 'files'}<Segmented
        value={filter}
        items={[{ value: 'all', label: 'All' }, { value: 'matched', label: 'Matched' }, { value: 'unmatched', label: unmatched ? `No match (${unmatched})` : 'No match' }]}
        onchange={setFilter}
      />{/if}
      <div class="find"><Input icon="search" type="search" aria-label="Filter the library" placeholder="Title or file name" autocomplete="off" bind:value={text} /></div>
    </div>
    {#if view === 'titles' && (files.loading || titles.length > 0)}
      <PosterGrid {titles} pending={files.loading ? 18 : 0} showKind />
    {:else if view === 'titles'}
      {@render empty()}
    {:else}<Table {columns} {rows} rowKey={(f) => f.id} loading={files.loading} defaultSort={{ key: 'title', dir: 'asc' }} rowActions={actions} {empty} />{/if}
  {/if}
</div>

{#if matching}
  {#key matching.id}<MatchDialog file={matching} onclose={() => (matching = null)} onsaved={saved} />{/key}
{/if}

{#if editing}
  <TitleEditor kind={editing.kind} id={idOf(editing)} onclose={() => (editing = null)} onchanged={() => void load()} />
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
    padding: var(--space-8) var(--s-gutter) 0;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
  }
  header > div {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
  }
  .quiet {
    margin: 0;
    color: var(--ink-muted);
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
  }
  .find {
    flex: 1 1 200px;
    max-width: 320px;
  }
  .title {
    display: block;
    max-width: 340px;
    overflow: hidden;
    text-overflow: ellipsis;
    text-decoration: none;
    white-space: nowrap;
  }
  .title:hover {
    text-decoration: underline;
  }
  .title span {
    margin-left: var(--space-2);
    font-weight: 400;
    color: var(--ink-muted);
  }
  .acts {
    display: flex;
    justify-content: flex-end;
  }
  @media (max-width: 720px) {
    .title {
      max-width: 200px;
    }
    .find {
      max-width: none;
    }
  }
</style>
