<script lang="ts">
  import { Button, ConfirmDialog, EmptyState, ErrorState, Skeleton, errorMessage, pushToast } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { personalApi } from '$lib/api/personal.js';
  import Artwork from '$lib/components/Artwork.svelte';
  import WatchBar from '$lib/components/WatchBar.svelte';
  import { dayText, episodeLine, minutes } from '$lib/format.js';
  import { titleHref, watchHref } from '$lib/links.js';
  import type { Progress } from '$lib/types/media.js';

  let items = $state.raw<Progress[]>([]);
  let cursor = $state<string | null>(null);
  let loaded = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function more(): Promise<void> {
    busy = true;
    error = null;
    try {
      const page = await personalApi.history(cursor);
      items = [...items, ...page.items];
      cursor = page.nextCursor;
      loaded = true;
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }
  onMount(() => void more());

  const days = $derived.by(() => {
    const out = new Map<string, Progress[]>();
    for (const p of items) {
      const day = dayText(p.updatedAt);
      out.set(day, [...(out.get(day) ?? []), p]);
    }
    return [...out];
  });

  const place = (p: Progress): string =>
    p.watched ? 'Watched' : p.durationSecs > p.positionSecs ? `${minutes(p.durationSecs - p.positionSecs)} left` : '';

  let removing = $state<Progress | null>(null);
  let deleting = $state(false);
  async function remove(): Promise<void> {
    const entry = removing;
    if (!entry) return;
    deleting = true;
    try {
      await personalApi.forget(entry.titleId, entry.videoId);
      items = items.filter((p) => p !== entry);
      removing = null;
    } catch (err) {
      pushToast({ title: 'Could not remove it', description: errorMessage(err), tone: 'danger' });
    } finally {
      deleting = false;
    }
  }
</script>

<svelte:head><title>History, Acheron</title></svelte:head>

<div class="page">
  <h1 class="u-page-title">History</h1>
  {#if !loaded && !error}
    <ul aria-busy="true">
      {#each { length: 8 } as _, i (i)}
        <li><div class="link"><Skeleton shape="block" height={81} /><span class="lines"><Skeleton width="40%" /><Skeleton width="60%" /></span></div></li>
      {/each}
    </ul>
  {:else if !loaded}
    <ErrorState title="Could not load your history" description={error ?? undefined} onretry={() => void more()} />
  {:else if items.length === 0}
    <EmptyState align="start" title="Nothing watched yet" description="What you play shows up here, with the place where you stopped." />
  {:else}
    {#each days as [day, entries] (day)}
      <section aria-label={day}>
        <h2 class="ac-heading">{day}</h2>
        <ul>
          {#each entries as p (`${p.titleId}/${p.videoId}`)}
            <li>
              <a class="link" href={watchHref(p.kind, p.titleId, p.videoId)} aria-label="Play {p.name} {episodeLine(p.season, p.episode, p.episodeName)}">
                <span class="picture"><Artwork src={p.background ?? p.poster} title={p.name} ratio="wide" />{#if !p.watched}<WatchBar position={p.positionSecs} duration={p.durationSecs} />{/if}</span>
                <span class="lines">
                  <span class="name">{p.name}</span>
                  <span>{episodeLine(p.season, p.episode, p.episodeName)}</span>
                  <span>{place(p)}</span>
                </span>
              </a>
              <div class="acts">
                <Button variant="ghost" icon="info" label="About {p.name}" tooltip="Details" href={titleHref(p.kind, p.titleId)} />
                <Button variant="ghost" icon="trash" label="Remove {p.name} from the history" tooltip="Remove" onclick={() => (removing = p)} />
              </div>
            </li>
          {/each}
        </ul>
      </section>
    {/each}
    {#if cursor || error}
      <div class="more">
        {#if error}<p role="alert">{error}</p>{/if}
        <Button loading={busy} onclick={() => void more()}>{error ? 'Try again' : 'Show older'}</Button>
      </div>
    {/if}
  {/if}
</div>

<ConfirmDialog
  open={removing !== null}
  title="Remove from the history?"
  description="Your place in {removing?.name ?? 'this title'}{removing?.kind === 'series' ? `, ${episodeLine(removing.season, removing.episode, null)},` : ''} is deleted."
  confirmLabel="Remove"
  tone="danger"
  loading={deleting}
  onclose={() => (removing = null)}
  onconfirm={() => void remove()}
/>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    max-width: 960px;
    padding: var(--space-8) var(--s-gutter) 0;
  }
  ul {
    margin: var(--space-2) 0 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) 0;
  }
  li + li {
    border-top: 1px solid var(--line);
  }
  .link {
    display: grid;
    grid-template-columns: 144px minmax(0, 1fr);
    align-items: center;
    gap: var(--space-4);
    flex: 1;
    min-width: 0;
    color: var(--ink);
    text-decoration: none;
    border-radius: var(--radius-md);
  }
  .picture {
    position: relative;
  }
  .lines {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    font-size: 13px;
    line-height: 18px;
    color: var(--ink-muted);
  }
  .name {
    font-size: 14px;
    line-height: 20px;
    font-weight: 500;
    color: var(--ink);
  }
  .acts {
    display: flex;
    flex: none;
  }
  .more {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-3);
  }
  .more p {
    margin: 0;
    color: var(--ink-muted);
  }
  @media (max-width: 720px) {
    .link {
      grid-template-columns: 104px minmax(0, 1fr);
      gap: var(--space-3);
    }
    .acts > :global(:first-child) {
      display: none;
    }
  }
</style>
