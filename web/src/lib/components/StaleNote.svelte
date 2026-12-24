<script lang="ts">
  import { Button, Callout } from '@aelytud/kronos-ui';

  interface Props {
    message: string;
    busy: boolean;
    onretry: () => void;
  }
  let { message, busy, onretry }: Props = $props();
</script>

<!-- A refresh failed, the page still shows what it had. -->
<Callout tone="warning" word="Not up to date">
  {message}
  {#snippet action()}<Button size="sm" icon="refresh" loading={busy} onclick={onretry}>Try again</Button>{/snippet}
</Callout>
