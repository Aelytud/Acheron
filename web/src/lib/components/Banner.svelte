<script lang="ts">
  import { Button } from '@aelytud/kronos-ui';
  import { browseApi } from '$lib/api/browse.js';
  import { titleHref, watchHref } from '$lib/links.js';
  import type { Progress, TitleSummary } from '$lib/types/media.js';
  import Backdrop from './Backdrop.svelte';
  import TitleHead from './TitleHead.svelte';
  import TrailerDialog from './TrailerDialog.svelte';

  interface Props {
    titles: TitleSummary[];
    /** Where the person is in a title, for "Resume". */
    started: (title: TitleSummary) => Progress | undefined;
  }
  let { titles, started }: Props = $props();

  const TURN_MS = 9000;
  const SWIPE_PX = 48;

  let index = $state(0);
  /** Turning stops for good once the person chose a title; under a finger it would only cause wrong taps. */
  let chosen = $state(matchMedia('(prefers-reduced-motion: reduce), (hover: none)').matches);
  let held = $state(false);
  let hidden = $state(false);
  const count = $derived(titles.length);
  const current = $derived(count ? index % count : 0);
  const turning = $derived(count > 1 && !chosen);
  const running = $derived(turning && !held && !hidden);

  /** Pictures are fetched one title ahead, not all at once. */
  let ready = $state.raw<ReadonlySet<number>>(new Set([0]));
  $effect(() => {
    const next = (current + 1) % Math.max(count, 1);
    if (!ready.has(current) || !ready.has(next)) ready = new Set([...ready, current, next]);
  });

  /* ---------- trailers: the start page does not know them, so each title is asked for with its picture ---------- */

  const keyOf = (t: TitleSummary): string => `${t.kind}/${t.id}`;
  let trailers = $state.raw<Readonly<Record<string, string | null>>>({});
  const asked = new Set<string>();
  let watching = $state.raw<{ video: string; name: string } | null>(null);
  $effect(() => {
    for (const i of ready) {
      const title = titles[i];
      if (!title || title.id.startsWith('local:') || asked.has(keyOf(title))) continue;
      asked.add(keyOf(title));
      // Without an answer there is just no button.
      browseApi.title(title.kind, title.id).then(
        (t) => (trailers = { ...trailers, [keyOf(title)]: t.trailer }),
        () => asked.delete(keyOf(title))
      );
    }
  });
  function watchTrailer(video: string, name: string): void {
    chosen = true;
    watching = { video, name };
  }

  function choose(to: number): void {
    chosen = true;
    index = (to + count) % count;
  }

  let from: number | null = null;
  function swiped(event: PointerEvent): void {
    const dx = from === null ? 0 : event.clientX - from;
    from = null;
    if (count > 1 && Math.abs(dx) > SWIPE_PX) choose(current + (dx < 0 ? 1 : -1));
  }
</script>

<svelte:document onvisibilitychange={() => (hidden = document.hidden)} />

<section
  class={['banner', { 'is-running': running }]}
  style:--turn="{TURN_MS}ms"
  aria-label="Popular now"
  aria-roledescription="carousel"
  onpointerenter={(e) => (held = e.pointerType === 'mouse')}
  onpointerleave={() => ((held = false), (from = null))}
  onfocusin={() => (held = true)}
  onfocusout={() => (held = false)}
  onpointerdown={(e) => (from = e.isPrimary && !(e.target as Element).closest('a, button') ? e.clientX : null)}
  onpointerup={swiped}
  onpointercancel={() => (from = null)}
>
  <!-- All titles lie on one another, so the banner keeps its height whatever the text. -->
  <div class="stack">
    {#each titles as title, i (`${title.kind}/${title.id}`)}
      {const place = $derived(started(title))}
      {const trailer = $derived(trailers[keyOf(title)])}
      <div class={['slide', { 'is-on': i === current }]} inert={i !== current}>
        <Backdrop src={ready.has(i) ? title.background : null} poster={title.background ? null : title.poster} first={i === 0} low>
          <TitleHead {title} level={2} />
          <p class="about">{title.description ?? ''}</p>
          <div class="acts">
            <Button variant="primary" icon="play" href={watchHref(title.kind, title.id, place?.videoId)}>{place ? 'Resume' : 'Play'}</Button>
            <Button href={titleHref(title.kind, title.id)}>More</Button>
            {#if trailer}<Button icon="monitor" onclick={() => watchTrailer(trailer, title.name)}>Trailer</Button>{/if}
          </div>
        </Backdrop>
      </div>
    {/each}
  </div>
  {#if count > 1}
    <div class="turn">
      <Button variant="ghost" size="sm" icon="chevron-left" label="Previous title" tooltip={false} onclick={() => choose(current - 1)} />
      <div class="marks">
        {#each titles as title, i (`${title.kind}/${title.id}`)}
          <button type="button" class={{ 'is-on': i === current }} aria-label={title.name} aria-current={i === current ? 'true' : undefined} onclick={() => choose(i)}>
            <span>{#if i === current && turning}{#key index}<i onanimationend={() => (index += 1)}></i>{/key}{/if}</span>
          </button>
        {/each}
      </div>
      <Button variant="ghost" size="sm" icon="chevron-right" label="Next title" tooltip={false} onclick={() => choose(current + 1)} />
    </div>
  {/if}
</section>

{#if watching}<TrailerDialog {...watching} onclose={() => (watching = null)} />{/if}

<style>
  section {
    position: relative;
    isolation: isolate;
    touch-action: pan-y;
  }
  .stack {
    display: grid;
  }
  .slide {
    display: grid;
    grid-area: 1 / 1;
    min-width: 0;
    opacity: 0;
    visibility: hidden;
    transition:
      opacity 600ms var(--ease-out),
      visibility 0s 600ms;
  }
  .slide.is-on {
    z-index: 1;
    opacity: 1;
    visibility: visible;
    transition: opacity 600ms var(--ease-out);
  }
  .about {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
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
  .turn {
    position: absolute;
    z-index: 2;
    right: calc(var(--s-gutter) - var(--space-2));
    bottom: 0;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    background: none;
    color: var(--ink);
  }
  .marks {
    display: flex;
  }
  .marks button {
    padding: var(--space-3) var(--space-1);
    border: 0;
    background: none;
    cursor: pointer;
  }
  .marks span {
    display: block;
    width: 12px;
    height: 3px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--ink) 28%, transparent);
    overflow: hidden;
    transition: width var(--dur-3) var(--ease-out);
  }
  .marks button:hover span {
    background: color-mix(in srgb, var(--ink) 60%, transparent);
  }
  .marks .is-on span {
    width: 32px;
  }
  .marks .is-on span:empty {
    background: var(--ink);
  }
  .marks button:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
    border-radius: var(--radius-sm);
  }
  /* The mark fills while the title is shown; the banner turns when it is full. */
  .marks i {
    display: block;
    height: 100%;
    background: var(--ink);
    transform-origin: left;
    animation: fill var(--turn) linear both paused;
  }
  .is-running .marks i {
    animation-play-state: running;
  }
  @keyframes fill {
    from {
      transform: scaleX(0);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .slide,
    .slide.is-on {
      transition: none;
    }
  }
  @media (max-width: 720px) {
    .turn {
      position: static;
      justify-content: center;
      margin-top: var(--space-2);
    }
    .turn > :global(.u-btn) {
      display: none;
    }
  }
</style>
