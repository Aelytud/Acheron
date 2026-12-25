<script lang="ts" module>
  /*
   * Glyphs the kit does not have: film and player controls. Drawn on the kit's 256 grid with its
   * 16 unit line, so they sit next to the Phosphor icons without a break.
   */
  const LINES = {
    film: ['M40 56h176v144H40z', 'M80 56v144', 'M176 56v144', 'M40 104h40', 'M40 152h40', 'M176 104h40', 'M176 152h40'],
    volume: ['M80 168H32V88h48l72-56v192z', 'M192 104a32 32 0 0 1 0 48', 'M218 80a68 68 0 0 1 0 96'],
    muted: ['M80 168H32V88h48l72-56v192z', 'M192 104l48 48', 'M240 104l-48 48'],
    fullscreen: ['M168 48h40v40', 'M88 208H48v-40', 'M208 168v40h-40', 'M48 88V48h40'],
    windowed: ['M208 88h-40V48', 'M48 168h40v40', 'M168 208v-40h40', 'M88 48v40H48'],
    pip: ['M32 56h192v144H32z', 'M128 120h64v48h-64z'],
    speech: ['M32 56h192v144H32z', 'M72 128h48', 'M152 128h32', 'M72 160h24', 'M128 160h56'],
    'thumb-up': ['M32 104h48v104H32z', 'M80 112l40-80a32 32 0 0 1 32 32v24h64a16 16 0 0 1 16 18l-12 88a16 16 0 0 1-16 14H80'],
    'thumb-down': ['M32 48h48v104H32z', 'M80 144l40 80a32 32 0 0 0 32-32v-24h64a16 16 0 0 0 16-18l-12-88a16 16 0 0 0-16-14H80'],
    back: ['M80 104H32V56', 'M32 104l33-33a88 88 0 1 1-1 124'],
    forward: ['M176 104h48V56', 'M224 104l-33-33a88 88 0 1 0 1 124']
  } as const;
  export type GlyphName = keyof typeof LINES;
</script>

<script lang="ts">
  interface Props {
    name: GlyphName;
    size?: number;
    /** Filled: the choice is made. */
    solid?: boolean;
  }
  let { name, size = 20, solid = false }: Props = $props();
</script>

<svg viewBox="0 0 256 256" width={size} height={size} class={{ solid }} aria-hidden="true">
  {#each LINES[name] as d (d)}<path {d} />{/each}
  {#if name === 'back' || name === 'forward'}<text x="128" y="158" text-anchor="middle">10</text>{/if}
</svg>

<style>
  svg {
    flex: none;
    display: block;
    fill: none;
    stroke: currentColor;
    stroke-width: 16;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .solid {
    fill: currentColor;
  }
  text {
    font: 600 76px var(--font-figure);
    fill: currentColor;
    stroke: none;
  }
</style>
