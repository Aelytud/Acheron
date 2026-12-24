<script lang="ts">
  import { ApiTokenManager, PageHeader, PageLayout } from '@aelytud/kronos-ui';
  import { api } from '$lib/api/client.js';
  import { session } from '$lib/state/session.svelte.js';
</script>

<svelte:head><title>API tokens, Acheron</title></svelte:head>

<PageLayout>
  {#snippet header()}
    <PageHeader title="API tokens" description="Tokens for scripts and other apps. They can do what you can do." />
  {/snippet}
  <ApiTokenManager {api} userPermissions={session.user?.permissions ?? []} isAdmin={session.isAdmin} samplePath="/api/v1/watchlist" />
</PageLayout>
