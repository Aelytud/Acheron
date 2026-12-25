<script lang="ts">
  import { Button, Dialog } from '@aelytud/kronos-ui';

  interface Props {
    /** YouTube id. */
    video: string;
    name: string;
    onclose: () => void;
  }
  let { video, name, onclose }: Props = $props();
  const id = $derived(encodeURIComponent(video));

  /** The player takes the focus when it starts by itself, and Escape would no longer close the dialog. */
  const STARTING_MS = 4000;
  const opened = performance.now();
  let end = $state<HTMLElement | null>(null);
  function keepFocus(): void {
    if (performance.now() - opened < STARTING_MS) setTimeout(() => end?.querySelector('button')?.focus({ preventScroll: true }));
  }
</script>

<svelte:window onblur={keepFocus} />

<!-- Nothing is asked of YouTube before somebody opens the trailer. -->
<Dialog open title="Trailer" description={name} maxWidth="min(1040px, calc((100vh - 220px) * 16 / 9))" {onclose}>
  <iframe
    src="https://www.youtube-nocookie.com/embed/{id}?autoplay=1&rel=0"
    title="Trailer of {name}"
    allow="autoplay; encrypted-media; fullscreen; picture-in-picture"
    allowfullscreen
    referrerpolicy="strict-origin-when-cross-origin"
  ></iframe>
  {#snippet footer()}
    <Button variant="ghost" icon="external-link" href="https://www.youtube.com/watch?v={id}" {...{ target: '_blank', rel: 'noopener noreferrer' }}>Open on YouTube</Button>
    <span bind:this={end}><Button onclick={onclose}>Close</Button></span>
  {/snippet}
</Dialog>

<style>
  iframe {
    display: block;
    width: 100%;
    aspect-ratio: 16 / 9;
    border: 0;
    border-radius: var(--radius-md);
    background: black;
  }
</style>
