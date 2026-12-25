<script lang="ts">
  import { afterNavigate, goto } from '$app/navigation';
  import { page } from '$app/state';
  import { Button, ErrorState, Icon, errorMessage } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { browseApi } from '$lib/api/browse.js';
  import { personalApi } from '$lib/api/personal.js';
  import Player from '$lib/components/player/Player.svelte';
  import { kindParam, titleHref, watchHref } from '$lib/links.js';
  import type { PlayRequest } from '$lib/player/controller.svelte.js';
  import type { TitlePage } from '$lib/types/media.js';
  import type { Preferences } from '$lib/types/system.js';

  // Fixed for the life of the page: the player itself changes episode and source.
  const kind = kindParam(page.params.kind);
  const id = page.params.id ?? '';

  let request = $state.raw<PlayRequest | null>(null);
  let prefs = $state.raw<Preferences | null>(null);
  let name = $state('');
  let background = $state<string | null>(null);
  let error = $state<string | null>(null);
  let cameFromApp = false;

  afterNavigate(({ from }) => {
    // `from` is there but without a URL when the page was opened directly.
    const path = from?.url?.pathname;
    if (path && !path.startsWith('/watch/') && !path.startsWith('/login')) cameFromApp = true;
  });

  function firstVideo(title: TitlePage): string | null {
    if (title.next) return title.next.videoId;
    if (kind === 'movie') return id;
    return (title.episodes.find((e) => e.season > 0) ?? title.episodes[0])?.videoId ?? null;
  }

  async function prepare(): Promise<void> {
    error = null;
    const wanted = page.url.searchParams.get('video');
    const at = page.url.searchParams.get('at');
    const streamId = page.url.searchParams.get('stream');
    const [title, preferences] = await Promise.allSettled([browseApi.title(kind, id), personalApi.preferences()]);
    prefs = preferences.status === 'fulfilled' ? preferences.value : null;
    const known = title.status === 'fulfilled' ? title.value : null;
    const videoId = wanted ?? (known ? firstVideo(known) : null);
    if (!videoId) {
      error = title.status === 'rejected' ? errorMessage(title.reason) : 'No episode is known for this series.';
      return;
    }
    name = known?.name ?? '';
    background = known?.background ?? null;
    const last = known?.progress.reduce<TitlePage['progress'][number] | null>((a, p) => (!a || p.updatedAt > a.updatedAt ? p : a), null);
    request = {
      kind,
      titleId: id,
      videoId,
      streamId,
      bingeGroup: last?.bingeGroup ?? null,
      startSecs: at !== null && Number.isFinite(Number(at)) ? Number(at) : null
    };
  }
  onMount(() => void prepare());

  function back(): void {
    if (cameFromApp) history.back();
    else void goto(titleHref(kind, id), { replaceState: true });
  }

  function follow(next: PlayRequest): void {
    void goto(watchHref(kind, id, next.videoId, next.streamId), { replaceState: true, noScroll: true, keepFocus: true });
  }
</script>

<svelte:head><title>{name ? `${name}, Acheron` : 'Acheron'}</title></svelte:head>

{#if request}
  <Player {request} {name} {background} {prefs} onback={back} onchange={follow} />
{:else}
  <main class="before" data-theme="true-dark">
    {#if error}
      <ErrorState title="Could not start" description={error} onretry={() => void prepare()} />
      <Button onclick={back}>Back</Button>
    {:else}
      <span role="status" aria-label="Loading"><Icon name="spinner" size={44} /></span>
      <Button onclick={back}>Back</Button>
    {/if}
  </main>
{/if}

<style>
  .before {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-4);
    background: black;
    color: var(--ink);
  }
</style>
