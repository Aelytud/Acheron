<script lang="ts">
  import { page } from '$app/state';
  import { Button, EmptyState, ErrorState } from '@aelytud/kronos-ui';
</script>

<svelte:head><title>{page.status === 404 ? 'Not found' : 'Error'}, Acheron</title></svelte:head>

<div class="page">
  {#if page.status === 404}
    <EmptyState title="This page does not exist" description="The address may be old or mistyped.">
      {#snippet action()}<Button href="/">Go to the start page</Button>{/snippet}
    </EmptyState>
  {:else}
    <ErrorState title="Something went wrong" description={page.error?.message} onretry={() => location.reload()} />
  {/if}
</div>

<style>
  .page {
    padding: var(--space-8) var(--s-gutter) 0;
  }
</style>
