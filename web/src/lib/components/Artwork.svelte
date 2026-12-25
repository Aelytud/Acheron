<script lang="ts">
  import { focusOf } from '$lib/picture.js';

  interface Props {
    src: string | null;
    /** Shown in place of a missing or broken picture. */
    title: string;
    ratio?: 'poster' | 'wide';
    /** Pictures at the top of the page load at once. */
    eager?: boolean;
  }
  let { src, title, ratio = 'poster', eager = false }: Props = $props();

  const focus = $derived(focusOf(src));
  let brokenSrc = $state<string | null>(null);
  const usable = $derived(src !== null && src !== brokenSrc);
</script>

<!-- The name is always written next to the picture, so the picture itself stays silent. -->
<span class="ac-edge art is-{ratio}">
  {#if usable}
    <img {src} alt="" style:object-position={focus} loading={eager ? 'eager' : 'lazy'} decoding="async" referrerpolicy="no-referrer" draggable="false" onerror={() => (brokenSrc = src)} />
  {:else}
    <span class="name" aria-hidden="true">{title}</span>
  {/if}
</span>

<style>
  .art {
    display: block;
    width: 100%;
    background: var(--bg-200);
  }
  .is-poster {
    aspect-ratio: 2 / 3;
  }
  .is-wide {
    aspect-ratio: 16 / 9;
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .name {
    display: flex;
    align-items: flex-end;
    height: 100%;
    padding: var(--space-3);
    font-size: 15px;
    line-height: 20px;
    font-weight: 600;
    color: var(--ink-muted);
    overflow-wrap: anywhere;
  }
</style>
