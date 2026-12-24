<script lang="ts">
  import { Button, Checkbox, EmptyState, ErrorState, Icon, Select, Skeleton } from '@aelytud/kronos-ui';
  import { browseApi } from '$lib/api/browse.js';
  import { fileSize, languageName } from '$lib/format.js';
  import { Resource } from '$lib/state/resource.svelte.js';
  import type { MediaKind } from '$lib/types/media.js';
  import type { StreamInfo, StreamList } from '$lib/types/playback.js';

  interface Props {
    kind: MediaKind;
    titleId: string;
    videoId: string;
    /** Source that is playing. */
    currentId?: string | null;
    onpick: (stream: StreamInfo) => void;
  }
  let { kind, titleId, videoId, currentId = null, onpick }: Props = $props();

  const list = new Resource<StreamList>();
  const load = (): Promise<void> => list.load(() => browseApi.streams(kind, titleId, videoId));
  $effect(() => {
    void videoId;
    list.reset();
    void load();
  });

  const LIBRARY = 'On this server';
  let resolution = $state('');
  let language = $state('');
  let readyOnly = $state(false);

  const all = $derived(list.data?.items ?? []);
  const unique = (values: string[]): string[] => [...new Set(values)];
  const resolutions = $derived(unique(all.map((s) => s.resolution ?? 'Unknown')));
  const languages = $derived(unique(all.flatMap((s) => s.languages.map(languageName))).sort());
  const ready = (s: StreamInfo): boolean => s.origin === 'library' || s.cached === true;
  const filtered = $derived(
    all.filter(
      (s) =>
        (!resolution || (s.resolution ?? 'Unknown') === resolution) &&
        (!language || s.languages.some((l) => languageName(l) === language)) &&
        (!readyOnly || ready(s))
    )
  );
  /** The server's order stays: it is what the person set up in AIOStreams. */
  const groups = $derived.by(() => {
    const out = new Map<string, StreamInfo[]>();
    for (const s of filtered) {
      const name = s.origin === 'library' ? LIBRARY : (s.resolution ?? 'Unknown resolution');
      out.set(name, [...(out.get(name) ?? []), s]);
    }
    return [...out].sort(([a], [b]) => Number(b === LIBRARY) - Number(a === LIBRARY));
  });

  function facts(s: StreamInfo): string {
    return [s.resolution, s.quality, s.encode, ...s.visualTags, ...s.audioTags].filter(Boolean).join(', ') || 'No details known';
  }
  function origin(s: StreamInfo): string {
    if (s.origin === 'library') return 'Library';
    const from = [s.addon, s.service].filter(Boolean).join(' on ');
    const state = s.cached === true ? 'ready at once' : s.cached === false ? 'has to be fetched first' : '';
    return [from, state].filter(Boolean).join(', ');
  }
</script>

{#if list.loading}
  <div class="wait" aria-busy="true">
    <p role="status">Asking your sources. This can take up to half a minute.</p>
    {#each { length: 6 } as _, i (i)}
      <div class="ghost"><Skeleton width="55%" /><Skeleton width="85%" /><Skeleton width="35%" /></div>
    {/each}
  </div>
{:else if !list.data}
  <ErrorState title="Could not load the sources" description={list.error ?? undefined} onretry={() => void load()} />
{:else}
  {#if all.length > 0}
    <div class="filters">
      <Select
        label="Resolution"
        bind:value={resolution}
        options={[{ value: '', label: 'All' }, ...resolutions.map((r) => ({ value: r, label: r }))]}
      />
      <Select
        label="Language"
        bind:value={language}
        options={[{ value: '', label: 'All' }, ...languages.map((l) => ({ value: l, label: l }))]}
      />
      <Checkbox label="Only what starts at once" bind:checked={readyOnly} />
    </div>
  {/if}

  {#each groups as [name, streams] (name)}
    <section aria-label={name}>
      <h3>{name} <span>{streams.length === 1 ? '1 source' : `${streams.length} sources`}</span></h3>
      <ul>
        {#each streams as s (s.id)}
          <li>
            <button type="button" aria-current={s.id === currentId || undefined} onclick={() => onpick(s)}>
              <span class="facts">
                <span>{facts(s)}</span>
                {#if s.sizeBytes}<span class="size">{fileSize(s.sizeBytes)}</span>{/if}
              </span>
              {#if s.filename}<span class="file">{s.filename}</span>{/if}
              <span class="more">
                <span>{[unique(s.languages.map(languageName)).join(', '), origin(s)].filter(Boolean).join('. ')}</span>
                {#if s.id === currentId}<span class="now"><Icon name="play" size={14} />Playing</span>{/if}
              </span>
            </button>
          </li>
        {/each}
      </ul>
    </section>
  {:else}
    {#if all.length > 0}
      <EmptyState title="No source matches the filters">
        {#snippet action()}
          <Button onclick={() => { resolution = language = ''; readyOnly = false; }}>Clear filters</Button>
        {/snippet}
      </EmptyState>
    {:else}
      <EmptyState title="No source found" description="None of your sources has this title at the moment.">
        {#snippet action()}<Button icon="refresh" loading={list.busy} onclick={() => void load()}>Search again</Button>{/snippet}
      </EmptyState>
    {/if}
  {/each}

  {#if list.data.errors.length > 0}
    <section class="errors" aria-label="Sources that did not answer">
      <h3>Did not answer</h3>
      <ul>{#each list.data.errors as message, i (i)}<li>{message}</li>{/each}</ul>
    </section>
  {/if}
{/if}

<style>
  .filters {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-3);
    margin-bottom: var(--space-5);
  }
  .filters > :global(:last-child) {
    grid-column: 1 / -1;
  }
  .wait {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .wait p {
    margin: 0 0 var(--space-2);
    color: var(--ink-muted);
  }
  .ghost {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
    border-radius: var(--radius-md);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  h3 {
    margin: 0 0 var(--space-2);
    font-size: 14px;
    line-height: 20px;
    font-weight: 600;
  }
  h3 span {
    margin-left: var(--space-1);
    font-weight: 400;
    color: var(--ink-muted);
  }
  section + section {
    margin-top: var(--space-6);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  button {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: 100%;
    padding: var(--space-3);
    border: 0;
    border-radius: var(--radius-md);
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--line-strong);
    color: var(--ink);
    font: inherit;
    text-align: left;
    cursor: pointer;
    content-visibility: auto;
    contain-intrinsic-size: auto 84px;
  }
  button:hover,
  button[aria-current] {
    box-shadow: inset 0 0 0 1px var(--control-border-hover);
  }
  .facts {
    display: flex;
    justify-content: space-between;
    gap: var(--space-4);
    font-weight: 500;
  }
  .size {
    flex: none;
    font-weight: 400;
    font-variant-numeric: tabular-nums;
  }
  .file {
    font-size: 13px;
    line-height: 18px;
    color: var(--ink-muted);
    overflow-wrap: anywhere;
  }
  .more {
    display: flex;
    justify-content: space-between;
    gap: var(--space-4);
    font-size: 13px;
    line-height: 18px;
    color: var(--ink-muted);
  }
  .now {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    flex: none;
    color: var(--ink);
  }
  .errors li {
    font-size: 13px;
    line-height: 18px;
    color: var(--ink-muted);
  }
</style>
