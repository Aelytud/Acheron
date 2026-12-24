<script lang="ts">
  import { ErrorState, KeyValue, Section, Skeleton, Status } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { systemApi } from '$lib/api/system.js';
  import { pollVisible } from '$lib/poll.js';
  import { Resource } from '$lib/state/resource.svelte.js';
  import type { SystemStatus } from '$lib/types/system.js';
  import ScanLine from './ScanLine.svelte';
  import StaleNote from './StaleNote.svelte';

  const res = new Resource<SystemStatus>();
  const load = (): Promise<void> => res.load(systemApi.status);
  onMount(() => pollVisible(load, 30_000));

  const sources = $derived(res.data?.aiostreams);
  const playback = $derived(res.data?.playback);
</script>

{#if res.loading}
  <Skeleton lines={6} />
{:else if !res.data}
  <ErrorState title="Could not read the state of the server" description={res.error ?? undefined} onretry={() => void load()} />
{:else}
  {#if res.error}<StaleNote message={res.error} busy={res.busy} onretry={() => void load()} />{/if}
  <Section title="Sources">
    {#if sources}
      <div class="line">
        <Status tone={!sources.configured ? undefined : sources.ok ? 'success' : 'danger'}>
          {!sources.configured ? 'AIOStreams is not set up' : sources.ok ? 'AIOStreams answers' : 'AIOStreams does not answer'}
        </Status>
        {#if sources.version}<span>Version {sources.version}</span>{/if}
      </div>
      {#if !sources.configured}<p>Only files of the library can be played.</p>{/if}
      {#if sources.error}<p>{sources.error}</p>{/if}
    {/if}
  </Section>
  <Section title="Library"><ScanLine scan={res.data.library} /></Section>
  <Section title="Playback">
    {#if playback}
      <KeyValue
        items={[
          { label: 'Playing now', value: playback.active },
          { label: 'Streams at the same time', value: `Up to ${playback.maxSessions}` },
          { label: 'Conversions at the same time', value: `Up to ${playback.maxTranscodes}` }
        ]}
      />
    {/if}
  </Section>
{/if}

<style>
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-4);
  }
  .line span,
  p {
    color: var(--ink-muted);
  }
  p {
    margin: 0;
  }
</style>
