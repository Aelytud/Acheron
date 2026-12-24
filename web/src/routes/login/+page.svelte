<script lang="ts">
  import { LoginPage } from '@aelytud/kronos-ui';
  import { session } from '$lib/state/session.svelte.js';
</script>

<svelte:head><title>Sign in, Acheron</title></svelte:head>

<LoginPage {session} appName="Acheron" logo="/logo.svg" tagline="Films and series, from your sources and your own library." />
