<script lang="ts">
  interface Props {
    text: string;
    lines?: number;
  }
  let { text, lines = 4 }: Props = $props();

  let node = $state<HTMLParagraphElement | null>(null);
  let open = $state(false);
  let cut = $state(false);
  $effect(() => {
    void text;
    if (!node) return;
    const measure = (): void => {
      if (node && !open) cut = node.scrollHeight > node.clientHeight + 2;
    };
    const watcher = new ResizeObserver(measure);
    watcher.observe(node);
    return () => watcher.disconnect();
  });
</script>

<p class={{ 'is-open': open }} style:--lines={lines} bind:this={node}>{text}</p>
{#if cut || open}<button type="button" aria-expanded={open} onclick={() => (open = !open)}>{open ? 'Show less' : 'Read more'}</button>{/if}

<style>
  p {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: var(--lines);
    line-clamp: var(--lines);
    margin: var(--space-3) 0 0;
    overflow: hidden;
    font-size: 15px;
    line-height: 23px;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
  p.is-open {
    display: block;
  }
  button {
    margin-top: var(--space-1);
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    font-weight: 500;
    color: var(--ink-muted);
    cursor: pointer;
    border-radius: var(--radius-sm);
  }
  button:hover {
    color: var(--ink);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
</style>
