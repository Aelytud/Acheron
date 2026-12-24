<script lang="ts">
  import { Callout } from '@aelytud/kronos-ui';
  import type { ScanStatus } from '$lib/types/library.js';

  interface Props {
    scan: ScanStatus;
  }
  let { scan }: Props = $props();

  const count = (n: number, one: string, many: string): string => `${n.toLocaleString('en-GB')} ${n === 1 ? one : many}`;
  const at = (iso: string): string => new Date(iso).toLocaleString('en-GB', { dateStyle: 'medium', timeStyle: 'short' });
  const text = $derived.by(() => {
    if (scan.running) {
      const seen = count(scan.filesSeen, 'file', 'files');
      return scan.filesTotal ? `Looking through the folders: ${scan.filesSeen} of ${count(scan.filesTotal, 'file', 'files')}.` : `Looking through the folders: ${seen} so far.`;
    }
    if (!scan.finishedAt) return 'The folders were not scanned yet.';
    const changes = [scan.added > 0 ? `${scan.added} added` : '', scan.removed > 0 ? `${scan.removed} removed` : ''].filter(Boolean).join(', ');
    return `Last scan ${at(scan.finishedAt)}: ${count(scan.filesSeen, 'file', 'files')}${changes ? `, ${changes}` : ', no changes'}.`;
  });
</script>

<p role="status">{text}</p>
{#each scan.errors as error, i (i)}<Callout tone="warning" word="Scan">{error}</Callout>{/each}

<style>
  p {
    margin: 0;
    color: var(--ink-muted);
    font-variant-numeric: tabular-nums;
  }
</style>
