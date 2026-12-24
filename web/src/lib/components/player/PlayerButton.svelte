<script lang="ts">
  import { Icon, type IconName } from '@aelytud/kronos-ui';
  import Glyph, { type GlyphName } from '../Glyph.svelte';

  interface Props {
    label: string;
    /** Key shown in the hint. */
    shortcut?: string;
    icon?: IconName;
    glyph?: GlyphName;
    size?: number;
    /** For buttons that open a panel. */
    expanded?: boolean;
    onclick: () => void;
    class?: string;
  }
  let { label, shortcut, icon, glyph, size = 22, expanded, onclick, class: className = '' }: Props = $props();
</script>

<!-- The kit's Tooltip hangs on the body and would be invisible in fullscreen: a plain title. -->
<button
  type="button"
  class="pb {className}"
  aria-label={label}
  aria-expanded={expanded}
  title={shortcut ? `${label} (${shortcut})` : label}
  {onclick}
>
  {#if glyph}<Glyph name={glyph} {size} />{:else if icon}<Icon name={icon} {size} />{/if}
</button>

<style>
  .pb {
    display: grid;
    place-items: center;
    flex: none;
    width: 44px;
    height: 44px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--ink);
    cursor: pointer;
    transition: background-color var(--dur-1) var(--ease-out);
  }
  .pb:hover,
  .pb[aria-expanded='true'] {
    background: var(--press);
  }
  @media (max-width: 720px) {
    .pb {
      width: 40px;
    }
  }
</style>
