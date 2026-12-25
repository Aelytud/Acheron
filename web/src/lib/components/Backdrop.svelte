<script lang="ts">
  import type { Snippet } from 'svelte';
  import { focusOf, widePicture } from '$lib/picture.js';

  interface Props {
    src: string | null;
    /** Stands beside the text when there is no wide picture. */
    poster?: string | null;
    children: Snippet;
    /** The first picture of the page; others wait. */
    first?: boolean;
    /** Leaves room for the first row below it. */
    low?: boolean;
  }
  let { src, poster = null, children, first = true, low = false }: Props = $props();

  let brokenSrc = $state<string | null>(null);
  let brokenPoster = $state<string | null>(null);
  let loaded = $state<string | null>(null);
  const usable = $derived(src !== null && src !== brokenSrc);
  const card = $derived(!usable && poster !== null && poster !== brokenPoster);
  const wide = $derived(src ? widePicture(src) : null);
</script>

<!--
  The picture fades into the page, whatever its colour: it is masked, nothing is painted over it.
  The text stands on the page itself and is readable in every theme and on every picture.
-->
<div class={['backdrop', { 'is-plain': !usable, 'is-low': low }]}>
  {#if usable}
    <img
      class={['wide', { 'is-loaded': loaded === src }]}
      {src}
      srcset={wide === src ? undefined : `${src} 1280w, ${wide} 1920w`}
      sizes="(max-width: 720px) 100vw, 72vw"
      alt=""
      fetchpriority={first ? 'high' : 'low'}
      referrerpolicy="no-referrer"
      draggable="false"
      style:object-position={focusOf(src)}
      onload={() => (loaded = src)}
      onerror={() => (brokenSrc = src)}
    />
  {/if}
  <div class="content">{@render children()}</div>
  {#if card}
    <span class="ac-edge card"><img src={poster} alt="" referrerpolicy="no-referrer" draggable="false" onerror={() => (brokenPoster = poster)} /></span>
  {/if}
</div>

<style>
  .backdrop {
    position: relative;
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: var(--space-12);
    min-height: var(--hero-h);
    padding: var(--space-8) var(--s-gutter) 0;
    color: var(--ink);
    isolation: isolate;
  }
  .is-low {
    min-height: var(--banner-h);
  }
  /* Keeps the river of the page off the picture and the text; it shows in the free corner. */
  .backdrop::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -2;
    background: var(--bg-000);
    mask-image: radial-gradient(ellipse 46% 60% at 0 0, transparent 20%, black 100%), linear-gradient(to top, transparent, black 32px);
    mask-composite: intersect;
  }
  .wide {
    position: absolute;
    inset: 0 0 0 auto;
    z-index: -1;
    width: 72%;
    height: 100%;
    object-fit: cover;
    object-position: 50% 22%;
    opacity: 0;
    transition: opacity 400ms var(--ease-out);
    mask-image:
      linear-gradient(to right, transparent, rgb(0 0 0 / 0.1) 20%, rgb(0 0 0 / 0.62) 40%, black 60%),
      linear-gradient(to top, transparent, rgb(0 0 0 / 0.5) 18%, black 44%);
    mask-composite: intersect;
  }
  .wide.is-loaded {
    opacity: 1;
  }
  .content {
    width: min(600px, 100%);
    min-width: 0;
  }
  .card {
    flex: none;
    width: 220px;
    aspect-ratio: 2 / 3;
  }
  .card img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  /* Nothing to show: only as tall as the text. */
  .backdrop.is-plain {
    min-height: 0;
  }
  @media (max-width: 1080px) {
    .content {
      width: min(460px, 100%);
    }
    .wide {
      mask-image:
        linear-gradient(to right, transparent 6%, rgb(0 0 0 / 0.1) 26%, rgb(0 0 0 / 0.6) 46%, black 68%),
        linear-gradient(to top, transparent, rgb(0 0 0 / 0.5) 18%, black 44%);
    }
  }
  @media (max-width: 720px) {
    .backdrop {
      min-height: 0;
      padding-top: 50vw;
    }
    .wide {
      inset: 0 0 auto;
      width: 100%;
      height: 62vw;
      mask-image: linear-gradient(to top, transparent, rgb(0 0 0 / 0.34) 24%, black 60%);
    }
    .backdrop.is-plain {
      flex-direction: column-reverse;
      align-items: flex-start;
      gap: var(--space-4);
      padding-top: var(--space-6);
    }
    .card {
      width: 132px;
    }
    .content {
      width: 100%;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .wide {
      transition: none;
    }
  }
</style>
