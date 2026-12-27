<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { Button, CopyValue, Dialog, EmptyState, ErrorState, Segmented, errorMessage, pushToast } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { tiersApi } from '$lib/api/tiers.js';
  import Artwork from '$lib/components/Artwork.svelte';
  import PosterGrid from '$lib/components/PosterGrid.svelte';
  import TierBoard from '$lib/components/TierBoard.svelte';
  import WatchBar from '$lib/components/WatchBar.svelte';
  import { minutes } from '$lib/format.js';
  import { titleHref } from '$lib/links.js';
  import { Resource } from '$lib/state/resource.svelte.js';
  import { place } from '$lib/tiers.js';
  import type { SeenTitle, Tier, Tiers, TierTitle } from '$lib/types/tiers.js';

  const seen = new Resource<SeenTitle[]>();
  const tiers = new Resource<Tiers>();
  async function load(): Promise<void> {
    await Promise.all([seen.load(tiersApi.seen), tiers.load(tiersApi.get)]);
  }
  onMount(() => void load());

  const tab = $derived(page.url.searchParams.get('tab') === 'tiers' ? 'tiers' : 'all');
  const show = (v: string): void => void goto(v === 'tiers' ? '/watched?tab=tiers' : '/watched', { replaceState: true, keepFocus: true, noScroll: true });

  let kind = $state('all');
  const shown = $derived((seen.data ?? []).filter((s) => kind === 'all' || s.latest.kind === kind));
  function stateOf({ latest: p, watched }: SeenTitle): string {
    if (p.kind === 'movie') return p.watched ? 'Watched' : p.durationSecs > p.positionSecs ? `${minutes(p.durationSecs - p.positionSecs)} left` : 'Started';
    return watched ? `${watched} ${watched === 1 ? 'episode' : 'episodes'} watched` : 'Started';
  }

  const placed = $derived(new Set(tiers.data?.titles.map((t) => t.id)));
  const open = $derived((seen.data ?? []).filter((s) => !placed.has(s.latest.titleId)).map(({ latest: p }) => ({ id: p.titleId, kind: p.kind, name: p.name, poster: p.poster })));

  /** One after the other, so that the last change wins. */
  let queue = Promise.resolve();
  function move(title: Omit<TierTitle, 'tier'>, tier: Tier | null, before?: string): void {
    if (!tiers.data) return;
    const titles = place(tiers.data.titles, title, tier, before);
    if (titles === tiers.data.titles) return;
    tiers.data = { ...tiers.data, titles };
    queue = queue
      .then(() => tiersApi.save(titles))
      .catch((err: unknown) => {
        pushToast({ title: 'Could not save your tier list', description: errorMessage(err), tone: 'danger' });
        return tiers.load(tiersApi.get);
      });
  }

  let sharing = $state(false);
  let busy = $state(false);
  const link = $derived(tiers.data?.share ? `${page.url.origin}/tiers/${tiers.data.share}` : '');
  async function share(on: boolean): Promise<void> {
    if (!tiers.data) return;
    busy = true;
    try {
      let id: string | null = null;
      if (on) id = (await tiersApi.share()).share;
      else await tiersApi.unshare();
      tiers.data = { ...tiers.data, share: id };
    } catch (err) {
      pushToast({ title: on ? 'Could not make the link' : 'Could not end the sharing', description: errorMessage(err), tone: 'danger' });
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head><title>{tab === 'tiers' ? 'Tier list' : 'Watched'}, Acheron</title></svelte:head>

<div class="page">
  <header>
    <h1 class="u-page-title">Watched</h1>
    <Segmented items={[{ value: 'all', label: 'Everything' }, { value: 'tiers', label: 'Tier list' }]} value={tab} onchange={show} />
    <span class="end">
      {#if tab === 'tiers' && tiers.data?.titles.length}
        <Button icon="users" onclick={() => (sharing = true)}>Share</Button>
      {:else if tab === 'all' && seen.data?.length}
        <Segmented items={[{ value: 'all', label: 'All' }, { value: 'movie', label: 'Movies' }, { value: 'series', label: 'Series' }]} value={kind} onchange={(v) => (kind = v)} />
      {/if}
    </span>
  </header>

  {#if seen.loading || (tab === 'tiers' && tiers.loading)}
    <PosterGrid titles={[]} pending={12} />
  {:else if !seen.data || (tab === 'tiers' && !tiers.data)}
    <ErrorState title="Could not load what you have watched" description={seen.error ?? tiers.error ?? undefined} onretry={() => void load()} />
  {:else if !seen.data.length}
    <EmptyState align="start" title="Nothing watched yet" description="What you play or mark as watched shows up here, and you can sort it into your tier list." />
  {:else if tab === 'tiers' && tiers.data}
    <p class="how">Drag a title into a row, or tap it and choose one.</p>
    <TierBoard titles={tiers.data.titles} {open} onplace={move} />
  {:else if !shown.length}
    <p class="how">Nothing here yet.</p>
  {:else}
    <ul>
      {#each shown.map((entry) => ({ entry, p: entry.latest })) as { entry, p } (p.titleId)}
        <li>
          <a href={titleHref(p.kind, p.titleId)}>
            <span class="picture"><Artwork src={p.poster} title={p.name} />{#if !p.watched}<WatchBar position={p.positionSecs} duration={p.durationSecs} />{/if}</span>
            <span class="name">{p.name}</span>
            <span class="state">{stateOf(entry)}</span>
          </a>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<Dialog open={sharing} title="Share your tier list" maxWidth="480px" onclose={() => (sharing = false)}>
  {#if link}
    <div class="share">
      <CopyValue value={link} label="Copy the link" />
      <p>Everyone with an account here can open the link. It always shows your list as it is now.</p>
    </div>
  {:else}
    <p class="how">You get a link to send. Everyone with an account here can open it and sees your name, your rows and nothing else you watched.</p>
  {/if}
  {#snippet footer()}
    {#if link}
      <Button variant="ghost" loading={busy} onclick={() => void share(false)}>Stop sharing</Button>
      <Button variant="primary" onclick={() => (sharing = false)}>Done</Button>
    {:else}
      <Button variant="ghost" onclick={() => (sharing = false)}>Cancel</Button>
      <Button variant="primary" loading={busy} onclick={() => void share(true)}>Make a link</Button>
    {/if}
  {/snippet}
</Dialog>

<style>
  .page { display: flex; flex-direction: column; gap: var(--space-6); padding: var(--space-8) var(--s-gutter) 0; }
  header { display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-3) var(--space-6); min-height: 36px; }
  .end { margin-left: auto; }
  ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(var(--poster), 30%), 1fr)); gap: var(--space-6) var(--space-4); margin: 0; padding: 0; list-style: none; }
  li { min-width: 0; }
  a { display: block; color: var(--ink); text-decoration: none; border-radius: var(--radius-md); }
  .picture { position: relative; display: block; }
  .name, .state { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .name { margin-top: var(--space-2); font-weight: 500; }
  .state { font-size: 13px; line-height: 18px; color: var(--ink-muted); }
  .how, .share p { margin: 0; color: var(--ink-muted); }
  .share { display: flex; flex-direction: column; gap: var(--space-3); min-width: 0; }
  @media (max-width: 720px) {
    .end { margin-left: 0; }
    ul { gap: var(--space-5) var(--space-3); }
  }
</style>
