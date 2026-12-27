<script lang="ts">
  import { onMount } from 'svelte';
  import { fileSize, languageName } from '$lib/format.js';
  import type { PlayerController, PlayerStats } from '$lib/player/controller.svelte.js';
  import { bitrate } from '$lib/player/traffic.js';

  interface Props {
    player: PlayerController;
  }
  let { player }: Props = $props();

  let now = $state.raw<PlayerStats | null>(null);
  let fps = $state<number | null>(null);
  onMount(() => {
    let last: { at: number; frames: number } | null = null;
    const look = (): void => {
      const stats = player.measure();
      const at = performance.now();
      const count = last && !stats.isPaused ? Math.round(((stats.frames - last.frames) * 1000) / (at - last.at)) : 0;
      fps = count > 0 ? count : null;
      last = { at, frames: stats.frames };
      now = stats;
    };
    look();
    const timer = setInterval(look, 1000);
    return () => clearInterval(timer);
  });

  const secs = (value: number): string => `${Math.floor(value)} s`;
  const HOW = { direct: 'File as it is', remux: 'Picture as it is', transcode: 'Converted on the server' };
  const session = $derived(player.session);
  const audio = $derived(session?.audioTracks.find((t) => t.index === session.audioIndex) ?? null);
  const rows = $derived.by((): [string, string | null | false][] => {
    if (!now) return [];
    const { traffic } = now;
    const isMeasured = traffic.bytes > 0;
    const known = session?.stream.sizeBytes && player.duration > 0 ? (session.stream.sizeBytes * 8) / player.duration : null;
    const rate = isMeasured ? traffic.rate : known;
    return [
      ['Network speed', isMeasured && traffic.speed !== null && bitrate(traffic.speed)],
      ['Needed for this video', rate !== null && bitrate(rate)],
      ['Loaded', isMeasured && fileSize(traffic.bytes)],
      ['Server answers after', traffic.waitMs !== null && `${Math.round(traffic.waitMs)} ms`],
      ['Loaded ahead', secs(now.aheadSecs)],
      ['Ready on the server', now.readySecs !== null && `${secs(now.readySecs)} ahead`],
      ['Stops while loading', String(now.stops)],
      ['Playback', session && HOW[session.mode]],
      ['Picture', now.width > 0 && `${now.width} x ${now.height}${session?.hdr ? ', HDR' : ''}${fps ? `, ${fps} fps` : ''}`],
      ['File', session && [session.height && `${session.width} x ${session.height}`, session.videoCodec?.toUpperCase()].filter(Boolean).join(', ')],
      ['Dropped pictures', `${now.dropped} of ${now.frames}`],
      ['Sound', audio && `${languageName(audio.language)}, ${audio.codec.toUpperCase()}, ${audio.channels} channels`],
      ['Source', session && [session.stream.addon, session.stream.sizeBytes && fileSize(session.stream.sizeBytes)].filter(Boolean).join(', ')]
    ];
  });
</script>

<dl class="stats" aria-label="Statistics">
  {#each rows as [name, value] (name)}
    {#if value}<div><dt>{name}</dt><dd>{value}</dd></div>{/if}
  {/each}
  {#if session?.stream.filename}<p>{session.stream.filename}</p>{/if}
</dl>

<style>
  .stats {
    position: absolute;
    /* Below the bar with the name. */
    top: calc(76px + env(safe-area-inset-top));
    left: var(--edge);
    width: min(360px, calc(100vw - 2 * var(--edge)));
    margin: 0;
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-lg);
    background: rgb(0 0 0 / 0.75);
    font-size: 13px;
    line-height: 20px;
    /* A click still reaches the picture. */
    pointer-events: none;
  }
  div {
    display: flex;
    justify-content: space-between;
    gap: var(--space-4);
  }
  dt {
    flex: none;
    color: var(--ink-muted);
  }
  dd {
    margin: 0;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  p {
    margin: var(--space-2) 0 0;
    color: var(--ink-muted);
    overflow-wrap: anywhere;
  }
</style>
