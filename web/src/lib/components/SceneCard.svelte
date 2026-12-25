<script lang="ts">
  import { clock } from '$lib/format.js';
  import type { Scene } from '$lib/types/media.js';
  import Artwork from './Artwork.svelte';

  interface Props {
    scene: Scene;
    href: string;
  }
  let { scene, href }: Props = $props();
</script>

<a {href} aria-label="Play from {clock(scene.atSecs)}{scene.title ? `, ${scene.title}` : ''}">
  <Artwork src={scene.picture} title="" ratio="wide" />
  <span>{#if scene.title}<b>{scene.title}</b>{/if}{clock(scene.atSecs)}</span>
</a>

<style>
  a {
    display: block;
    color: var(--ink-muted);
    text-decoration: none;
    border-radius: var(--radius-md);
  }
  span {
    display: flex;
    justify-content: space-between;
    gap: var(--space-3);
    margin-top: var(--space-2);
    font-size: 13px;
    line-height: 18px;
    font-variant-numeric: tabular-nums;
  }
  b {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
    color: var(--ink);
  }
</style>
