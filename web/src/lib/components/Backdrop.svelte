<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    src: string | null;
    children: Snippet;
    /** The first picture of the page; others wait. */
    first?: boolean;
  }
  let { src, children, first = true }: Props = $props();

  let brokenSrc = $state<string | null>(null);
  const usable = $derived(src !== null && src !== brokenSrc);
</script>

<!--
  Text on a picture. Dark in every theme: the scrim under the text is close to black, so the
  contrast does not depend on the picture, and a light scrim would wash the artwork out.
-->
<div class={['backdrop ac-edge', { 'is-plain': !usable }]} data-theme="true-dark">
  {#if usable}
    <img {src} alt="" fetchpriority={first ? 'high' : 'low'} referrerpolicy="no-referrer" draggable="false" onerror={() => (brokenSrc = src)} />
    <div class="scrim"></div>
  {/if}
  <div class="content">{@render children()}</div>
</div>

<style>
  .backdrop {
    display: flex;
    align-items: flex-end;
    min-height: var(--banner-h);
    margin: 0 var(--s-gutter);
    border-radius: var(--radius-lg);
    background: var(--bg-100);
    color: var(--ink);
    isolation: isolate;
  }
  /* The picture is not a control here. */
  .backdrop:hover::after {
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ink) 14%, transparent);
  }
  img,
  .scrim {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: -1;
  }
  img {
    object-fit: cover;
    object-position: 50% 20%;
  }
  .scrim {
    background:
      linear-gradient(to right, rgb(0 0 0 / 0.86), rgb(0 0 0 / 0.8) 38%, rgb(0 0 0 / 0.3) 62%, transparent 82%),
      linear-gradient(to top, rgb(0 0 0 / 0.5), transparent 40%);
  }
  .content {
    width: min(680px, 100%);
    padding: var(--space-8);
  }
  @media (max-width: 720px) {
    .backdrop {
      min-height: 0;
      padding-top: 46vw;
    }
    img {
      height: 78vw;
    }
    .scrim {
      background: linear-gradient(to bottom, transparent 18vw, rgb(0 0 0 / 0.78) 48vw, var(--bg-100) 77vw);
    }
    .content {
      padding: var(--space-4);
    }
  }
  /* Nothing to show: only as tall as the text. */
  .backdrop.is-plain {
    min-height: 0;
    padding-top: 0;
  }
</style>
