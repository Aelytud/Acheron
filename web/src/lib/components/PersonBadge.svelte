<script lang="ts" module>
  export const COLORS = ['Blue', 'Green', 'Amber', 'Red', 'Purple', 'Teal'] as const;
</script>

<script lang="ts">
  interface Props {
    name: string;
    color: number;
    size?: number;
  }
  let { name, color, size = 96 }: Props = $props();
  const initial = $derived([...name.trim()][0]?.toUpperCase() ?? '');
</script>

<span class="badge" data-color={color} style:width="{size}px" style:height="{size}px" style:font-size="{Math.round(size * 0.4)}px" aria-hidden="true">{initial}</span>

<style>
  .badge {
    --hue: 255;
    display: grid;
    place-items: center;
    flex: none;
    border-radius: 50%;
    background: oklch(0.52 0.13 var(--hue));
    color: white;
    font-weight: 500;
    line-height: 1;
    user-select: none;
  }
  .badge[data-color='1'] { --hue: 150; }
  .badge[data-color='2'] { --hue: 70; }
  .badge[data-color='3'] { --hue: 25; }
  .badge[data-color='4'] { --hue: 310; }
  .badge[data-color='5'] { --hue: 200; }
</style>
