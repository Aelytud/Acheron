<script lang="ts">
  import { clock } from '$lib/format.js';
  import type { Chapter } from '$lib/types/playback.js';

  interface Props {
    time: number;
    duration: number;
    bufferedTo: number;
    chapters: Chapter[];
    onseek: (time: number) => void;
    /** Dragging or not: the controls stay visible meanwhile. */
    ondrag?: (active: boolean) => void;
  }
  let { time, duration, bufferedTo, chapters, onseek, ondrag }: Props = $props();

  let bar = $state<HTMLDivElement | null>(null);
  let width = $state(0);
  let dragged = $state<number | null>(null);
  let hovered = $state<number | null>(null);

  const shown = $derived(dragged ?? time);
  const share = (t: number): number => (duration > 0 ? Math.max(0, Math.min(1, t / duration)) : 0);
  const hint = $derived(dragged ?? hovered);
  const chapterAt = (t: number): string | null => chapters.find((c) => t >= c.startSecs && t < c.endSecs)?.title ?? null;
  const hintName = $derived(hint === null ? null : chapterAt(hint));
  const marks = $derived(chapters.map((c) => c.startSecs).filter((s) => s > 1 && s < duration - 1));

  function timeAt(e: PointerEvent): number {
    const box = bar!.getBoundingClientRect();
    return Math.max(0, Math.min(1, (e.clientX - box.left) / box.width)) * duration;
  }
  function down(e: PointerEvent): void {
    if (e.button !== 0 || duration <= 0) return;
    bar!.setPointerCapture(e.pointerId);
    dragged = timeAt(e);
    ondrag?.(true);
  }
  function move(e: PointerEvent): void {
    if (dragged !== null) dragged = timeAt(e);
    else if (e.pointerType === 'mouse' && duration > 0) hovered = timeAt(e);
  }
  function release(commit: boolean): void {
    if (dragged === null) return;
    if (commit) onseek(dragged);
    dragged = null;
    ondrag?.(false);
  }
  function key(e: KeyboardEvent): void {
    const to = e.key === 'Home' ? 0 : e.key === 'End' ? duration : e.key === 'PageUp' ? time + 60 : e.key === 'PageDown' ? time - 60 : null;
    if (to === null) return;
    e.preventDefault();
    onseek(to);
  }
</script>

<div
  bind:this={bar}
  bind:clientWidth={width}
  class={['seek', { 'is-active': dragged !== null }]}
 
  role="slider"
  tabindex="0"
  aria-label="Position"
  aria-valuemin="0"
  aria-valuemax={Math.round(duration)}
  aria-valuenow={Math.round(shown)}
  aria-valuetext="{clock(shown)} of {clock(duration)}"
  onpointerdown={down}
  onpointermove={move}
  onpointerup={() => release(true)}
  onpointercancel={() => release(false)}
  onpointerleave={() => (hovered = null)}
  onkeydown={key}
>
  <div class="track">
    <div class="buffer" style:transform="scaleX({share(bufferedTo)})"></div>
    <div class="played" style:transform="scaleX({share(shown)})"></div>
    {#each marks as mark (mark)}<span class="mark" style:left="{share(mark) * 100}%"></span>{/each}
  </div>
  <span class="knob" style:left="{share(shown) * 100}%"></span>
  {#if hint !== null}
    <span class="hint" style:left="clamp(48px, {share(hint) * width}px, calc(100% - 48px))">
      {#if hintName}<span class="hint-name">{hintName}</span>{/if}{clock(hint)}
    </span>
  {/if}
</div>

<style>
  .seek {
    position: relative;
    height: 24px;
    display: flex;
    align-items: center;
    cursor: pointer;
    touch-action: none;
    border-radius: var(--radius-sm);
  }
  .track {
    position: relative;
    flex: 1;
    height: 4px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--ink) 28%, transparent);
    overflow: hidden;
  }
  .buffer,
  .played {
    position: absolute;
    inset: 0;
    transform-origin: left;
  }
  .buffer {
    background: color-mix(in srgb, var(--ink) 32%, transparent);
  }
  .played {
    background: var(--accent);
  }
  .mark {
    position: absolute;
    inset-block: 0;
    width: 2px;
    background: var(--bg-000);
  }
  .knob {
    position: absolute;
    width: 14px;
    height: 14px;
    translate: -50% 0;
    border-radius: 50%;
    background: var(--ink);
    pointer-events: none;
  }
  .hint {
    position: absolute;
    bottom: 100%;
    translate: -50% 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    max-width: 220px;
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-sm);
    background: var(--bg-100);
    box-shadow: inset 0 0 0 1px var(--line-strong);
    font-size: 13px;
    line-height: 18px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    pointer-events: none;
  }
  .hint-name {
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--ink-muted);
  }
</style>
