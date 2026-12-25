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
      sizes="(max-width: 720px) 100vw, 84vw"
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
    --wide: min(84vw, 1800px);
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
  /* The drawing behind the page begins below the picture; its dots would show through the soft edges. */
  .backdrop:not(.is-plain)::before {
    content: '';
    position: absolute;
    inset: 0 0 auto;
    z-index: -2;
    width: 100%;
    height: calc(var(--wide) * 9 / 16);
    background: linear-gradient(to top, transparent, var(--bg-000) 30%);
  }
  .is-low {
    min-height: var(--banner-h);
  }
  /* The whole picture, nothing cut off: it reaches below the text and fades out behind the first row. */
  .wide {
    position: absolute;
    inset: 0 0 auto auto;
    z-index: -1;
    pointer-events: none;
    width: var(--wide);
    height: auto;
    aspect-ratio: 16 / 9;
    object-fit: cover;
    object-position: 50% 22%;
    opacity: 0;
    transition: opacity 400ms var(--ease-out);
    mask-image:
      linear-gradient(to right, transparent, rgb(0 0 0 / 0.04) 7%, rgb(0 0 0 / 0.18) 17%, rgb(0 0 0 / 0.48) 29%, rgb(0 0 0 / 0.82) 41%, black 52%),
      linear-gradient(to bottom, black 40%, rgb(0 0 0 / 0.55) 56%, rgb(0 0 0 / 0.16) 72%, rgb(0 0 0 / 0.04) 86%, transparent);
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
        linear-gradient(to right, transparent, rgb(0 0 0 / 0.1) 22%, rgb(0 0 0 / 0.55) 42%, black 64%),
        linear-gradient(to bottom, black 40%, rgb(0 0 0 / 0.55) 56%, rgb(0 0 0 / 0.16) 72%, rgb(0 0 0 / 0.04) 86%, transparent);
    }
  }
  @media (max-width: 720px) {
    .backdrop {
      --wide: 110vw;
      min-height: 0;
      padding-top: 50vw;
    }
    .wide {
      inset: 0 0 auto;
      width: 100%;
      height: 62vw;
      aspect-ratio: auto;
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
