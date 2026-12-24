<script lang="ts">
  interface Props {
    position: number;
    duration: number;
  }
  let { position, duration }: Props = $props();
  const share = $derived(duration > 0 ? Math.min(1, position / duration) : 0);
</script>

<!-- How far a film was watched, along the lower edge of its picture. The text next to it says the same. -->
{#if share > 0.01}
  <span class="bar" aria-hidden="true"><span style:transform="scaleX({share})"></span></span>
{/if}

<style>
  .bar {
    position: absolute;
    inset: auto var(--space-2) var(--space-2);
    height: 4px;
    border-radius: 2px;
    background: rgb(0 0 0 / 0.72);
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.5);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transform-origin: left;
  }
</style>
