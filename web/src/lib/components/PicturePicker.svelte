<script lang="ts">
  import { Button, Select, Slider, errorMessage, pushToast } from '@aelytud/kronos-ui';
  import { untrack } from 'svelte';
  import { libraryApi } from '$lib/api/library.js';
  import { clock } from '$lib/format.js';
  import { fitPicture } from '$lib/picture.js';
  import type { ImageSlot, PictureState, TitleFile } from '$lib/types/library.js';
  import type { MediaKind, Scene } from '$lib/types/media.js';
  import Artwork from './Artwork.svelte';

  interface Props {
    kind: MediaKind;
    id: string;
    slot: ImageSlot;
    files: TitleFile[];
    /** Places the server found worth a look. */
    scenes: (Scene & { fileId: string })[];
    state: PictureState;
    current: string | null;
    name: string;
    onchanged: () => Promise<void>;
  }
  let { kind, id, slot, files, scenes, state: from, current, name, onchanged }: Props = $props();

  const ORIGIN: Record<PictureState, string> = {
    original: 'From the catalog',
    automatic: 'Taken from the video by the scan',
    chosen: 'Chosen by hand'
  };

  let fileId = $state(untrack(() => files[0]?.id ?? ''));
  const length = $derived(files.find((f) => f.id === fileId)?.durationSecs ?? 0);
  let at = $state(untrack(() => Math.round((files[0]?.durationSecs ?? 0) * 0.14)));

  /** The server cuts every preview out of the video, so it follows the slider with a delay. */
  let preview = $state<string | null>(null);
  let waiting = $state(true);
  let failed = $state(false);
  $effect(() => {
    if (!fileId) return;
    const url = libraryApi.frameUrl(fileId, slot, Math.min(at, length));
    waiting = true;
    const timer = setTimeout(() => {
      if (url === untrack(() => preview)) waiting = false;
      preview = url;
    }, 250);
    return () => clearTimeout(timer);
  });

  /** Titles with many files: only the scenes of the chosen one. */
  const places = $derived(scenes.filter((s) => s.fileId === fileId));
  /** A chapter begins between two pictures; a moment later it shows itself. */
  const inside = (s: Scene): number => Math.min(Math.round(s.atSecs) + (s.title ? 3 : 0), Math.floor(length));

  let busy = $state<'frame' | 'upload' | 'reset' | null>(null);
  async function change(what: 'frame' | 'upload' | 'reset', action: () => Promise<unknown>): Promise<void> {
    busy = what;
    try {
      await action();
      await onchanged();
    } catch (err) {
      pushToast({ title: 'Could not change the picture', description: errorMessage(err), tone: 'danger' });
    } finally {
      busy = null;
    }
  }

  let chooser = $state<HTMLInputElement | null>(null);
  function upload(): void {
    const file = chooser?.files?.[0];
    if (chooser) chooser.value = '';
    if (file) void change('upload', async () => libraryApi.uploadImage(kind, id, slot, await fitPicture(file, slot)));
  }
</script>

<div class={['picker', `is-${slot}`]}>
  <section aria-label="Picture now">
    <h3>Now</h3>
    <Artwork src={current} title={name} ratio={slot === 'poster' ? 'poster' : 'wide'} eager />
    <p>{current ? ORIGIN[from] : 'No picture yet'}</p>
    <div class="acts">
      <Button size="sm" icon="upload" loading={busy === 'upload'} disabled={busy !== null} onclick={() => chooser?.click()}>Upload</Button>
      {#if from === 'chosen'}
        <Button size="sm" variant="ghost" icon="undo" loading={busy === 'reset'} disabled={busy !== null} onclick={() => void change('reset', () => libraryApi.resetImage(kind, id, slot))}>Undo choice</Button>
      {/if}
    </div>
    <input type="file" accept="image/*" hidden bind:this={chooser} onchange={upload} />
  </section>

  {#if fileId}
    <section aria-label="Picture from the video">
      <h3>From the video</h3>
      <div class={['frame', { 'is-waiting': waiting }]} aria-busy={waiting}>
        <Artwork src={null} title={failed ? 'No picture at this time' : ''} ratio={slot === 'poster' ? 'poster' : 'wide'} />
        {#if preview && !failed}<img src={preview} alt="Video at {clock(at)}" onload={() => (waiting = false)} onerror={() => ((waiting = false), (failed = true))} />{/if}
      </div>
      {#if files.length > 1}
        <Select label="File" value={fileId} options={files.map((f) => ({ value: f.id, label: f.name }))} onchange={(v) => ((fileId = v), (failed = false))} />
      {/if}
      <Slider label="Time" min={0} max={Math.max(1, Math.floor(length))} step={1} format={clock} bind:value={at} onchange={() => (failed = false)} />
      {#if places.length > 0}
        <ul>
          {#each places as s (s.atSecs)}
            <li>
              <button type="button" class="ac-edge" aria-label="{s.title ?? 'Scene'} at {clock(s.atSecs)}" aria-pressed={at === inside(s)} onclick={() => ((at = inside(s)), (failed = false))}>
                <img src={s.picture} alt="" loading="lazy" />
              </button>
            </li>
          {/each}
        </ul>
      {/if}
      <div class="acts">
        <Button size="sm" variant="primary" loading={busy === 'frame'} disabled={busy !== null || waiting || failed} onclick={() => void change('frame', () => libraryApi.takeFrame(kind, id, slot, fileId, Math.min(at, length)))}>Use this picture</Button>
      </div>
    </section>
  {/if}
</div>

<style>
  .picker {
    display: grid;
    gap: var(--space-6);
  }
  .is-poster {
    grid-template-columns: repeat(2, minmax(0, 220px));
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
  }
  h3,
  p {
    margin: 0;
  }
  h3 {
    font-size: 13px;
    line-height: 18px;
    font-weight: 500;
  }
  p {
    font-size: 13px;
    line-height: 18px;
    color: var(--ink-muted);
  }
  .is-background {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  @media (max-width: 560px) {
    .is-background {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .frame {
    position: relative;
    border-radius: var(--radius-md);
    overflow: hidden;
  }
  .frame img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: opacity var(--dur-2) var(--ease-out);
  }
  .is-waiting img {
    opacity: 0.5;
  }
  ul {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li button {
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--bg-200);
    aspect-ratio: 16 / 9;
    cursor: pointer;
  }
  li img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  li button[aria-pressed='true']::after {
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
</style>
