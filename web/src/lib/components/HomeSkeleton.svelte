<script lang="ts">
  import { Skeleton } from '@aelytud/kronos-ui';
</script>

<div aria-busy="true" aria-label="Loading">
  <div class="hero"><Skeleton width={280} height={64} /><Skeleton width={220} /><Skeleton lines={2} /><Skeleton width={160} height={32} /></div>
  {#each [true, false, false] as wide, i (i)}
    <div class="head"><Skeleton width={180} height={20} /></div>
    <div class={['row', { 'is-wide': wide }]}>
      {#each { length: 12 } as _, j (j)}<div class="card"><Skeleton shape="block" height="auto" /><Skeleton width="70%" /></div>{/each}
    </div>
  {/each}
</div>

<style>
  .hero {
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: var(--space-4);
    height: var(--banner-h);
    padding: 0 var(--s-gutter);
  }
  .hero > :global(*) {
    max-width: 520px;
  }
  .head {
    display: flex;
    align-items: center;
    height: 24px;
    margin: var(--space-8) 0 var(--space-3);
    padding: 0 var(--s-gutter);
  }
  .row {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: var(--poster);
    gap: var(--space-4);
    padding: 0 var(--s-gutter);
    overflow: hidden;
  }
  .row.is-wide {
    grid-auto-columns: var(--still);
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .card > :global(:first-child) {
    aspect-ratio: 2 / 3;
    border-radius: var(--radius-md);
  }
  .is-wide .card > :global(:first-child) {
    aspect-ratio: 16 / 9;
  }
</style>
