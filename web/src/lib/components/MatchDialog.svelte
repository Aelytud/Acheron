<script lang="ts">
  import { Button, Dialog, Input, NumberInput, Segmented, errorMessage, pushToast } from '@aelytud/kronos-ui';
  import { untrack } from 'svelte';
  import { browseApi } from '$lib/api/browse.js';
  import { libraryApi } from '$lib/api/library.js';
  import { yearText } from '$lib/format.js';
  import type { LibraryFile } from '$lib/types/library.js';
  import type { MediaKind, TitleSummary } from '$lib/types/media.js';
  import Artwork from './Artwork.svelte';

  interface Props {
    file: LibraryFile;
    onclose: () => void;
    onsaved: (file: LibraryFile) => void;
  }
  let { file, onclose, onsaved }: Props = $props();

  // The dialog is mounted per file: the start values are read once.
  const start = untrack(() => file);
  let kind = $state<MediaKind>(start.kind);
  let query = $state(start.parsedName);
  let season = $state(start.season ?? 1);
  let episode = $state(start.episode ?? 1);
  let chosen = $state<string | null>(start.titleId);
  let results = $state.raw<TitleSummary[] | null>(null);
  let searchError = $state<string | null>(null);
  let saving = $state<'match' | 'clear' | 'automatic' | null>(null);

  $effect(() => {
    const q = query.trim();
    if (q.length < 2) {
      results = [];
      return;
    }
    const abort = new AbortController();
    const timer = setTimeout(() => {
      browseApi
        .search(q, abort.signal)
        .then((found) => {
          results = found;
          searchError = null;
        })
        .catch((err: unknown) => {
          if (!abort.signal.aborted) searchError = errorMessage(err);
        });
    }, 300);
    return () => {
      clearTimeout(timer);
      abort.abort();
    };
  });

  const matching = $derived((results ?? []).filter((t) => t.kind === kind && !t.id.startsWith('local:')).slice(0, 12));

  async function save(action: 'match' | 'clear' | 'automatic'): Promise<void> {
    saving = action;
    try {
      const series = kind === 'series';
      onsaved(
        await libraryApi.match(file.id, {
          kind,
          titleId: action === 'match' ? chosen : null,
          season: series ? season : null,
          episode: series ? episode : null,
          automatic: action === 'automatic'
        })
      );
    } catch (err) {
      pushToast({ title: 'Could not save the match', description: errorMessage(err), tone: 'danger' });
    } finally {
      saving = null;
    }
  }
</script>

<Dialog open title="Which title is this?" description={file.path} maxWidth="560px" {onclose}>
  <div class="form">
    <Segmented items={[{ value: 'movie', label: 'Movie' }, { value: 'series', label: 'Series' }]} value={kind} onchange={(v) => { kind = v as MediaKind; chosen = null; }} />
    <Input label="Title" icon="search" autocomplete="off" bind:value={query} />
    {#if kind === 'series'}
      <div class="numbers">
        <NumberInput label="Season" min={0} bind:value={season} />
        <NumberInput label="Episode" min={0} bind:value={episode} />
      </div>
    {/if}
    <div class="results" role="group" aria-label="Titles found" aria-busy={results === null}>
      {#each matching as t (t.id)}
        <button type="button" aria-pressed={chosen === t.id} onclick={() => (chosen = t.id)}>
          <span class="poster"><Artwork src={t.poster} title="" /></span>
          <span class="text"><span>{t.name}</span><span class="year">{yearText(t.year)}</span></span>
        </button>
      {:else}
        <p role="status">{searchError ?? (results === null ? 'Searching' : 'No title found. Try another spelling.')}</p>
      {/each}
    </div>
  </div>
  {#snippet footer()}
    {#if file.matchLocked}
      <Button variant="ghost" loading={saving === 'automatic'} onclick={() => void save('automatic')}>Match by name again</Button>
    {:else if file.titleId}
      <Button variant="ghost" loading={saving === 'clear'} onclick={() => void save('clear')}>Remove match</Button>
    {/if}
    <Button onclick={onclose}>Cancel</Button>
    <Button variant="primary" disabled={!chosen} loading={saving === 'match'} onclick={() => void save('match')}>Save match</Button>
  {/snippet}
</Dialog>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }
  .numbers {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-3);
  }
  .results {
    --r-inner: calc(var(--radius-md) - var(--space-1));
    height: 280px;
    padding: var(--space-1);
    overflow-y: auto;
    border-radius: var(--radius-md);
    box-shadow: inset 0 0 0 1px var(--line-strong);
  }
  .results p {
    margin: 0;
    padding: var(--space-3);
    color: var(--ink-muted);
  }
  button {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    width: 100%;
    padding: var(--space-2);
    border: 0;
    border-radius: var(--r-inner);
    background: transparent;
    color: var(--ink);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  button:hover {
    background: var(--hover);
  }
  button[aria-pressed='true'] {
    background: var(--press);
    box-shadow: inset 0 0 0 1px var(--control-border-hover);
  }
  button:focus-visible {
    outline-offset: -2px;
  }
  .poster {
    flex: none;
    width: 36px;
  }
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .year {
    font-size: 13px;
    line-height: 18px;
    color: var(--ink-muted);
  }
</style>
