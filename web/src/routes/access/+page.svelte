<script lang="ts">
  import { AccessManager, EmptyState, PageHeader, PageLayout } from '@aelytud/kronos-ui';
  import { api } from '$lib/api/client.js';
  import SharedFolders from '$lib/components/SharedFolders.svelte';
  import { session } from '$lib/state/session.svelte.js';
</script>

<svelte:head><title>Access & groups, Acheron</title></svelte:head>

<PageLayout>
  {#snippet header()}
    <PageHeader title="Access & groups" description="Which group may watch, see the library and manage it." />
  {/snippet}
  {#if session.canViewAccess}
    <AccessManager {api} canManage={session.canManageAccess} />
    <SharedFolders canManage={session.canManageAccess} />
  {:else}
    <EmptyState align="start" title="You cannot see the access groups" description="Ask whoever runs this server." />
  {/if}
</PageLayout>
