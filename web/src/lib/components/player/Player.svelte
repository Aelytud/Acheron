<script lang="ts">
  import { Button, Icon, registerHotkey, reducedMotion } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { fade } from 'svelte/transition';
  import { clock, episodeLine, languageCode, languageName } from '$lib/format.js';
  import { ORIGINAL_HEIGHT, PlayerController, SOURCE_PROBLEMS, type PlayRequest } from '$lib/player/controller.svelte.js';
  import { COUNTDOWN_SECS, nextOfferAt, skippableIntro, wantedFirst, wantedSubtitle, wishesOf } from '$lib/player/tracks.js';
  import type { Episode } from '$lib/types/media.js';
  import type { OwnPreferences } from '$lib/types/system.js';
  import type { AudioTrack, StreamInfo, SubtitleTrack } from '$lib/types/playback.js';
  import SourceList from '../SourceList.svelte';
  import ChoiceList from './ChoiceList.svelte';
  import PlayerButton from './PlayerButton.svelte';
  import PlayerStats from './PlayerStats.svelte';
  import SeekBar from './SeekBar.svelte';

  interface Props {
    /** What to start with; after that the player itself changes episode and source. */
    request: PlayRequest;
    /** Known before the server answers. */
    name: string;
    background: string | null;
    prefs: OwnPreferences | null;
    onback: () => void;
    /** Another episode or source was chosen in the player. */
    onchange: (request: PlayRequest) => void;
  }
  let { request: initial, name, background, prefs, onback, onchange }: Props = $props();

  let root = $state<HTMLDivElement | null>(null);
  let video = $state<HTMLVideoElement | null>(null);
  let still = $state<HTMLCanvasElement | null>(null);
  let player = $state.raw<PlayerController | null>(null);

  /** What is meant to play now, not what played last. */
  const request = $derived(player?.request ?? initial);
  const session = $derived(player?.session ?? null);
  const paused = $derived(player?.paused ?? true);
  const problem = $derived(player?.problem ?? null);
  const waiting = $derived(!problem && (player === null || player.opening || (player.stalled && !paused)));

  /** The server may probe several sources first, which takes up to a minute. */
  let slow = $state(false);
  $effect(() => {
    if (!waiting) return;
    const timer = setTimeout(() => (slow = true), 5000);
    return () => {
      clearTimeout(timer);
      slow = false;
    };
  });

  /* ---------- requests ---------- */

  onMount(() => {
    const controller = new PlayerController(video!, still!, initial, prefs);
    player = controller;
    return () => controller.destroy();
  });

  function change(next: PlayRequest): void {
    panel = null;
    dismissedNext = false;
    offeredAt = null;
    player?.play(next);
    onchange(next);
  }

  function pickSource(stream: StreamInfo): void {
    change({ ...request, streamId: stream.id, bingeGroup: stream.bingeGroup, startSecs: player?.place ?? null });
  }

  // Only another source helps here: open the list right away.
  $effect(() => {
    if (problem && SOURCE_PROBLEMS.has(problem.code)) panel = 'sources';
  });

  /* ---------- next episode ---------- */

  const next = $derived(session?.nextEpisode ?? null);
  const autoplay = $derived(prefs?.autoplayNext ?? true);
  /** Named in the player before its session is there. */
  let upcoming = $state.raw<Episode | null>(null);
  let dismissedNext = $state(false);
  let offeredAt = $state<number | null>(null);
  const inOffer = $derived(
    next !== null && player !== null && !player.opening && player.duration > 0 &&
      (player.ended || player.time >= nextOfferAt(player.duration, session?.chapters ?? []))
  );
  const secondsLeft = $derived(
    offeredAt === null || !player ? COUNTDOWN_SECS : Math.max(0, Math.ceil(Math.min(offeredAt + COUNTDOWN_SECS, player.duration) - player.time))
  );
  $effect(() => {
    if (!inOffer) {
      offeredAt = null;
      dismissedNext = false;
    } else {
      offeredAt ??= player!.time;
    }
  });
  $effect(() => {
    if (inOffer && offeredAt !== null && autoplay && !dismissedNext && (secondsLeft === 0 || player?.ended)) playNext();
  });

  function playNext(): void {
    if (!next || !session) return;
    upcoming = next;
    change({ ...request, videoId: next.videoId, streamId: null, bingeGroup: session.stream.bingeGroup, startSecs: 0 });
  }

  const intro = $derived(player && !player.opening ? skippableIntro(session?.chapters ?? [], player.time) : null);

  /* ---------- controls: shown on movement, hidden while watching ---------- */

  type PanelName = 'tracks' | 'quality' | 'sources';
  let panel = $state<PanelName | null>(null);
  let hasStats = $state(false);
  let awake = $state(true);
  let dragging = $state(false);
  let sleepTimer: ReturnType<typeof setTimeout> | undefined;
  const controls = $derived(awake || waiting || paused || dragging || panel !== null || problem !== null);

  function wake(): void {
    awake = true;
    clearTimeout(sleepTimer);
    sleepTimer = setTimeout(() => (awake = false), 3000);
  }
  onMount(() => {
    wake();
    return () => clearTimeout(sleepTimer);
  });

  function toggle(name: PanelName): void {
    panel = panel === name ? null : name;
  }

  /* ---------- pointer: click plays, double click is fullscreen, double tap seeks ---------- */

  let clickTimer: ReturnType<typeof setTimeout> | undefined;
  let lastTap = { at: 0, side: 0 };
  let jump = $state<{ side: number; secs: number; id: number } | null>(null);
  let jumpTimer: ReturnType<typeof setTimeout> | undefined;

  function step(side: number): void {
    player?.skip(side * 10);
    const same = jump?.side === side;
    jump = { side, secs: (same ? jump!.secs : 0) + 10, id: (jump?.id ?? 0) + 1 };
    clearTimeout(jumpTimer);
    jumpTimer = setTimeout(() => (jump = null), 700);
  }

  function press(e: MouseEvent): void {
    if (panel && !problem) {
      panel = null;
      return;
    }
    const pointer = (e as PointerEvent).pointerType;
    if (pointer !== 'touch' && pointer !== 'pen') {
      clearTimeout(clickTimer);
      if (e.detail === 2) return void toggleFullscreen();
      clickTimer = setTimeout(() => player?.toggle(), 220);
      return;
    }
    const box = root!.getBoundingClientRect();
    const x = (e.clientX - box.left) / box.width;
    const side = x < 0.35 ? -1 : x > 0.65 ? 1 : 0;
    const now = performance.now();
    if (side !== 0 && side === lastTap.side && now - lastTap.at < 320) {
      lastTap = { at: now, side };
      step(side);
      return;
    }
    lastTap = { at: now, side };
    if (controls && !paused) {
      clearTimeout(sleepTimer);
      awake = false;
    } else {
      wake();
    }
  }

  /* ---------- fullscreen, picture in picture ---------- */

  let fullscreen = $state(false);
  const canPip = typeof document !== 'undefined' && document.pictureInPictureEnabled;

  type NativeFullscreen = HTMLVideoElement & { webkitEnterFullscreen?: () => void };

  async function toggleFullscreen(): Promise<void> {
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else if (root?.requestFullscreen) await root.requestFullscreen({ navigationUI: 'hide' });
      // iPhones only put the media element itself on the whole screen.
      else (video as NativeFullscreen | null)?.webkitEnterFullscreen?.();
    } catch {
      // Refused without a user gesture or by an iframe: the page stays as it is.
    }
  }

  async function togglePip(): Promise<void> {
    try {
      if (document.pictureInPictureElement) await document.exitPictureInPicture();
      else await video?.requestPictureInPicture();
    } catch {
      // Not ready yet: nothing to show in the small window.
    }
  }

  onMount(() => {
    const sync = (): void => {
      fullscreen = document.fullscreenElement !== null;
    };
    document.addEventListener('fullscreenchange', sync);
    return () => {
      document.removeEventListener('fullscreenchange', sync);
      if (document.fullscreenElement) void document.exitFullscreen();
      if (document.pictureInPictureElement) void document.exitPictureInPicture();
    };
  });

  /* ---------- keyboard ---------- */

  onMount(() => {
    const onButton = (): boolean => Boolean(document.activeElement?.closest('button, a, [role="listbox"], [role="option"]')) && document.activeElement!.matches(':focus-visible');
    const inPanel = (): boolean => panel !== null;
    const add = (combo: string, label: string, run: () => void, when: () => boolean = () => true): (() => void) =>
      registerHotkey(combo, () => { wake(); run(); }, { label, group: 'Player', when });
    const free = (): boolean => !inPanel();
    const offs = [
      add('space', 'Play or pause', () => player?.toggle(), () => !onButton()),
      add('k', 'Play or pause', () => player?.toggle()),
      add('left', 'Back 10 seconds', () => step(-1), free),
      add('right', 'Forward 10 seconds', () => step(1), free),
      add('j', 'Back 10 seconds', () => step(-1)),
      add('l', 'Forward 10 seconds', () => step(1)),
      add('up', 'Louder', () => player?.setVolume(player.volume + 0.05), free),
      add('down', 'Quieter', () => player?.setVolume(player.volume - 0.05), free),
      add('m', 'Mute', () => player?.toggleMute()),
      add('f', 'Fullscreen', () => void toggleFullscreen()),
      add('c', 'Subtitles on or off', toggleSubtitles),
      add('i', 'Statistics', () => (hasStats = !hasStats)),
      add('n', 'Next episode', playNext, () => next !== null),
      add('esc', 'Close the panel or leave', () => (panel ? (panel = null) : onback()), () => !document.fullscreenElement || panel !== null)
    ];
    return () => offs.forEach((off) => off());
  });

  /* ---------- system controls (media keys, lock screen) ---------- */

  $effect(() => {
    if (!('mediaSession' in navigator) || !session) return;
    const { title } = session;
    navigator.mediaSession.metadata = new MediaMetadata({
      title: title.episodeName ?? title.name,
      artist: title.episodeName ? `${title.name}, ${episodeLine(title.season, title.episode, null)}` : undefined,
      artwork: [title.poster, title.background].filter((src) => src !== null).map((src) => ({ src }))
    });
  });
  $effect(() => {
    if (!('mediaSession' in navigator)) return;
    const actions: [MediaSessionAction, MediaSessionActionHandler | null][] = [
      ['play', () => player?.resume()],
      ['pause', () => player?.pause()],
      ['seekbackward', (d) => player?.skip(-(d.seekOffset ?? 10))],
      ['seekforward', (d) => player?.skip(d.seekOffset ?? 10)],
      ['seekto', (d) => d.seekTime !== undefined && d.seekTime !== null && player?.seek(d.seekTime)],
      ['nexttrack', next ? playNext : null]
    ];
    const set = (action: MediaSessionAction, handler: MediaSessionActionHandler | null): void => {
      try {
        navigator.mediaSession.setActionHandler(action, handler);
      } catch {
        // This browser does not know the action.
      }
    };
    for (const [action, handler] of actions) set(action, handler);
    return () => {
      for (const [action] of actions) set(action, null);
      navigator.mediaSession.metadata = null;
    };
  });
  $effect(() => {
    if (!('mediaSession' in navigator) || !player || player.duration <= 0) return;
    navigator.mediaSession.playbackState = paused ? 'paused' : 'playing';
    navigator.mediaSession.setPositionState({ duration: player.duration, position: Math.min(player.time, player.duration) });
  });

  /* ---------- tracks and quality ---------- */

  const wishes = $derived(prefs ? wishesOf(prefs) : { audioLanguages: [], subtitleLanguages: [], subtitles: 'off' as const });
  const audioTracks = $derived(wantedFirst(session?.audioTracks ?? [], wishes.audioLanguages, languageCode));
  const subtitleTracks = $derived(wantedFirst(session?.subtitles ?? [], wishes.subtitleLanguages, languageCode));

  let lastSubtitle: SubtitleTrack | null = null;
  function toggleSubtitles(): void {
    const on = player?.subtitles.track ?? null;
    if (on) {
      lastSubtitle = on;
      player?.setSubtitle(null);
    } else {
      const track = session?.subtitles.find((t) => t.label === lastSubtitle?.label) ?? wantedSubtitle(session?.subtitles ?? [], wishes.subtitleLanguages, languageCode) ?? session?.subtitles.find((t) => !t.forced) ?? session?.subtitles[0];
      if (track) player?.setSubtitle(track);
    }
  }

  /** The channels are part of the label. */
  const audioHint = (t: AudioTrack): string => t.codec.toUpperCase();
  const trackName = (label: string, language: string | null): string => label || languageName(language);

  const heights = $derived([2160, 1440, 1080, 720, 480].filter((h) => h < (session?.stream.resolution ? parseInt(session.stream.resolution) : (session?.height ?? 0))));
  const qualities = $derived([
    ...(prefs?.maxHeight ? [{ key: 'preference', label: `Your limit, ${prefs.maxHeight}p` }] : []),
    { key: 'original', label: 'Original' },
    ...heights.map((h) => ({ key: String(h), label: `Up to ${h}p` }))
  ]);
  const quality = $derived.by(() => {
    const height = player?.maxHeight ?? null;
    if (height === null) return prefs?.maxHeight ? 'preference' : 'original';
    return height === ORIGINAL_HEIGHT ? 'original' : String(height);
  });
  function setQuality(key: string): void {
    panel = null;
    if (key === 'original') player?.setMaxHeight(prefs?.maxHeight ? ORIGINAL_HEIGHT : null);
    else player?.setMaxHeight(key === 'preference' ? null : Number(key));
  }
  const delivery = $derived.by(() => {
    if (!session) return '';
    const picture = [session.height ? `${session.height}p` : null, session.videoCodec?.toUpperCase(), session.hdr ? 'HDR' : null].filter(Boolean).join(' ');
    const how = { direct: 'The file is played unchanged.', remux: 'The picture is unchanged.', transcode: 'The server converts the picture for this browser.' }[session.mode];
    return `${picture}${picture ? '. ' : ''}${how}`;
  });

  const heading = $derived(session?.title ?? null);
  const under = $derived.by(() => {
    if (heading) return episodeLine(heading.season, heading.episode, heading.episodeName);
    return upcoming?.videoId === request.videoId ? episodeLine(upcoming.season, upcoming.episode, upcoming.name) : '';
  });
  const motion = $derived({ duration: reducedMotion() ? 0 : 160 });
</script>

<!-- Always dark: the film decides the light in the room, not the theme. -->
<div
  bind:this={root}
  class={['player', { 'is-idle': !controls, 'has-side': panel === 'sources' }]}
  data-theme="true-dark"
  data-nav="off"
  role="region"
  aria-label="Player"
  onpointermove={(e) => e.pointerType === 'mouse' && wake()}
  onfocusin={wake}
>
  <!-- svelte-ignore a11y_media_has_caption (subtitles are drawn below, see .subs) -->
  <video bind:this={video} playsinline preload="auto" disableremoteplayback></video>
  <canvas bind:this={still} hidden aria-hidden="true"></canvas>

  {#if background && !player?.seen}
    <img class="cover" src={background} alt="" referrerpolicy="no-referrer" transition:fade={motion} />
  {/if}

  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (the keys above do the same) -->
  <div class="surface" onclick={press}></div>

  {#if player && player.subtitles.shown.length > 0}
    <div class={['subs', { 'is-raised': controls }]} aria-live="off">
      {#each player.subtitles.shown as cue (cue)}
        <p class={{ 'is-top': cue.top }}>
          {#each cue.lines as line, i (i)}
            <span class="line">{#each line as s, j (j)}<span class={{ 'is-italic': s.italic, 'is-bold': s.bold }}>{s.text}</span>{/each}</span>
          {/each}
        </p>
      {/each}
    </div>
  {/if}

  {#if waiting}
    <div class="center" role="status"><div class="wait">
        <Icon name="spinner" size={44} />
        {#if slow}<p>Getting the video from the source. This can take up to a minute.</p>{:else}<span class="u-sr">Loading</span>{/if}
      </div></div>
  {/if}

  {#if jump}
    {#key jump.id}
      <p class={['jump', { 'is-forward': jump.side > 0 }]} role="status">{jump.side > 0 ? 'Forward' : 'Back'} {jump.secs} seconds</p>
    {/key}
  {/if}

  {#if controls}
    <header class="top" transition:fade={motion}>
      <PlayerButton icon="arrow-left" label="Back" shortcut="Esc" onclick={onback} />
      {#if heading || name}
        <div class="names">
          <h1>{heading?.name ?? name}</h1>
          {#if under}<p>{under}</p>{/if}
        </div>
      {/if}
      <span class="space"></span>
      <PlayerButton icon="gauge" label="Statistics" shortcut="I" expanded={hasStats} onclick={() => (hasStats = !hasStats)} />
    </header>
  {/if}

  {#if hasStats && player}<PlayerStats {player} />{/if}

  {#if problem}
    <div class="center">
      <div class="problem" role="alert">
        <h2>{problem.title}</h2>
        <p>{problem.detail}</p>
        <div class="acts">
          <Button icon="refresh" onclick={() => player?.retry()}>Try again</Button>
          {#if panel !== 'sources'}<Button variant="primary" icon="layers" onclick={() => (panel = 'sources')}>Choose source</Button>{/if}
        </div>
      </div>
    </div>
  {:else if player?.blocked}
    <div class="center">
      <button type="button" class="big" aria-label="Play" onclick={() => player?.resume()}><Icon name="play" size={36} /></button>
    </div>
  {/if}

  {#if !problem && player}
    <div class={['offers', { 'is-raised': controls }]}>
      {#if intro}
        <Button iconRight="skip-forward" onclick={() => player?.seek(intro.endSecs)}>Skip intro</Button>
      {/if}
      {#if inOffer && next && (!dismissedNext || player.ended)}
        <aside class="next" aria-label="Next episode" transition:fade={motion}>
          {#if next.thumbnail}<img src={next.thumbnail} alt="" referrerpolicy="no-referrer" />{/if}
          <div class="next-text">
            <p class="next-when">
              {autoplay && !dismissedNext ? `Next episode in ${secondsLeft} ${secondsLeft === 1 ? 'second' : 'seconds'}` : 'Next episode'}
            </p>
            <p class="next-name">{episodeLine(next.season, next.episode, next.name)}</p>
            <div class="acts">
              {#if !dismissedNext}<Button size="sm" onclick={() => (dismissedNext = true)}>{autoplay ? 'Cancel' : 'Not now'}</Button>{/if}
              <Button size="sm" variant="primary" icon="play" onclick={playNext}>Play now</Button>
            </div>
          </div>
        </aside>
      {/if}
    </div>

    {#if controls}
      <footer class="bottom" transition:fade={motion}>
        <SeekBar
          time={player.time}
          duration={player.duration}
          bufferedTo={player.bufferedTo}
          chapters={session?.chapters ?? []}
          onseek={(t) => player?.seek(t)}
          ondrag={(active) => { dragging = active; wake(); }}
        />
        <div class="bar">
          <PlayerButton icon={paused ? 'play' : 'pause'} size={26} label={paused ? 'Play' : 'Pause'} shortcut="Space" onclick={() => player?.toggle()} />
          <PlayerButton glyph="back" size={26} label="Back 10 seconds" shortcut="J" onclick={() => step(-1)} class="wide-only" />
          <PlayerButton glyph="forward" size={26} label="Forward 10 seconds" shortcut="L" onclick={() => step(1)} class="wide-only" />
          <div class="volume">
            <PlayerButton glyph={player.muted || player.volume === 0 ? 'muted' : 'volume'} label={player.muted ? 'Sound on' : 'Mute'} shortcut="M" onclick={() => player?.toggleMute()} />
            <!-- White on the picture, not on the page. kronos-lint-disable-next-line -->
            <input type="range"
              min="0"
              max="1"
              step="0.05"
              aria-label="Volume"
              value={player.muted ? 0 : player.volume}
              oninput={(e) => player?.setVolume(e.currentTarget.valueAsNumber)}
            />
          </div>
          <span class="clock">{clock(player.time)}{#if player.duration > 0}<span class="total">{` / ${clock(player.duration)}`}</span>{/if}</span>
          <span class="space"></span>
          {#if next}<PlayerButton icon="skip-forward" label="Next episode" shortcut="N" onclick={playNext} />{/if}
          {#if session && (session.subtitles.length > 0 || session.audioTracks.length > 1)}
            <PlayerButton glyph="speech" label="Audio and subtitles" expanded={panel === 'tracks'} onclick={() => toggle('tracks')} />
          {/if}
          <PlayerButton icon="sliders" label="Quality" expanded={panel === 'quality'} onclick={() => toggle('quality')} />
          <PlayerButton icon="layers" label="Source" expanded={panel === 'sources'} onclick={() => toggle('sources')} />
          {#if canPip}<PlayerButton glyph="pip" label="Picture in picture" onclick={() => void togglePip()} class="wide-only" />{/if}
          <PlayerButton glyph={fullscreen ? 'windowed' : 'fullscreen'} label={fullscreen ? 'Leave fullscreen' : 'Fullscreen'} shortcut="F" onclick={() => void toggleFullscreen()} />
        </div>

        {#if panel === 'tracks' && session}
          <div class="panel" transition:fade={motion}>
            {#if session.audioTracks.length > 0}
              <ChoiceList
                title="Audio"
                items={audioTracks.map((t) => ({ key: String(t.index), label: trackName(t.label, t.language), hint: audioHint(t) }))}
                value={String(session.audioIndex)}
                onpick={(key) => { panel = null; player?.setAudio(Number(key)); }}
              />
            {/if}
            {#if session.subtitles.length > 0}
              <ChoiceList
                title="Subtitles"
                items={[
                  { key: 'off', label: 'Off' },
                  ...subtitleTracks.map((t) => ({ key: String(t.id), label: trackName(t.label, t.language), hint: t.forced ? 'Signs only' : undefined }))
                ]}
                value={player.subtitles.track ? String(player.subtitles.track.id) : 'off'}
                onpick={(key) => { panel = null; player?.setSubtitle(session.subtitles.find((t) => String(t.id) === key) ?? null); }}
              />
            {/if}
          </div>
        {:else if panel === 'quality'}
          <div class="panel is-narrow" transition:fade={motion}>
            <ChoiceList title="Quality" items={qualities} value={quality} onpick={setQuality} />
            {#if delivery}<p class="note">{delivery}</p>{/if}
          </div>
        {/if}
      </footer>
    {/if}
  {/if}

  {#if panel === 'sources'}
    <section class="sources" aria-label="Sources" transition:fade={motion}>
      <header>
        <h2>Choose source</h2>
        <PlayerButton icon="x" size={20} label="Close" shortcut="Esc" onclick={() => (panel = null)} />
      </header>
      <div class="sources-body">
        <SourceList kind={request.kind} titleId={request.titleId} videoId={request.videoId} currentId={problem ? null : request.streamId} onpick={pickSource} />
      </div>
    </section>
  {/if}
</div>

<style>
  .player {
    --edge: max(var(--space-6), env(safe-area-inset-left), env(safe-area-inset-right));
    --side: min(520px, 100%);
    position: fixed;
    inset: 0;
    z-index: 40;
    overflow: hidden;
    background: black;
    color: var(--ink);
    user-select: none;
  }
  /* Next to the open list of sources, not under it. */
  .player.has-side :is(.center, .subs) {
    right: var(--side);
  }
  .player.is-idle {
    cursor: none;
  }
  video,
  canvas,
  .surface {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  video,
  canvas {
    object-fit: contain;
  }
  .cover {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0.35;
  }
  .surface {
    touch-action: manipulation;
  }

  .top,
  .bottom {
    position: absolute;
    inset-inline: 0;
  }
  .top {
    top: 0;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: calc(var(--space-4) + env(safe-area-inset-top)) var(--edge) var(--space-12) calc(var(--edge) - var(--space-3));
    padding-right: calc(var(--edge) - var(--space-3));
    background: linear-gradient(rgb(0 0 0 / 0.8), rgb(0 0 0 / 0.55) 55%, transparent);
    pointer-events: none;
  }
  .top > :global(button) {
    pointer-events: auto;
  }
  .names {
    min-width: 0;
  }
  .names h1,
  .names p {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .names h1 {
    font-size: 16px;
    line-height: 22px;
    font-weight: 600;
  }
  .bottom {
    bottom: 0;
    padding: var(--space-12) var(--edge) calc(var(--space-4) + env(safe-area-inset-bottom));
    background: linear-gradient(transparent, rgb(0 0 0 / 0.62) 40%, rgb(0 0 0 / 0.85));
  }
  .bar {
    display: flex;
    align-items: center;
    margin: var(--space-1) calc(var(--space-3) * -1) 0;
  }
  .space {
    flex: 1;
  }
  .clock {
    margin-left: var(--space-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .volume {
    display: flex;
    align-items: center;
  }
  .volume input {
    width: 88px;
    height: 24px;
    margin: 0 var(--space-1);
    accent-color: var(--ink);
    cursor: pointer;
  }

  .center {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    padding: var(--space-6);
    pointer-events: none;
  }
  .center > :global(*) {
    pointer-events: auto;
  }
  .center[role='status'] > :global(*) {
    pointer-events: none;
  }
  .wait {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-4);
    text-align: center;
  }
  .wait p {
    margin: 0;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-md);
    background: rgb(0 0 0 / 0.7);
  }
  .big {
    display: grid;
    place-items: center;
    width: 88px;
    height: 88px;
    border: 0;
    border-radius: 50%;
    background: rgb(0 0 0 / 0.7);
    box-shadow: inset 0 0 0 1px var(--control-border);
    color: var(--ink);
    cursor: pointer;
  }
  .big:hover {
    box-shadow: inset 0 0 0 1px var(--control-border-active);
  }
  .problem {
    max-width: 420px;
    padding: var(--space-6);
    border-radius: var(--radius-lg);
    background: var(--bg-100);
    box-shadow: inset 0 0 0 1px var(--line-strong);
  }
  .problem h2 {
    margin: 0 0 var(--space-2);
    font-size: 16px;
    line-height: 24px;
    font-weight: 600;
  }
  .problem p {
    margin: 0 0 var(--space-5);
    color: var(--ink-muted);
    user-select: text;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .jump {
    position: absolute;
    top: 50%;
    left: 12%;
    margin: 0;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-md);
    background: rgb(0 0 0 / 0.7);
    font-weight: 500;
    pointer-events: none;
  }
  .jump.is-forward {
    left: auto;
    right: 12%;
  }

  .subs {
    position: absolute;
    inset: var(--space-8) var(--edge);
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: var(--space-2);
    pointer-events: none;
    font-size: clamp(18px, 2.6vw, 40px);
    line-height: 1.35;
    font-weight: 500;
    text-align: center;
    transition: translate var(--dur-3) var(--ease-out);
  }
  .subs.is-raised {
    translate: 0 -96px;
  }
  .subs p {
    margin: 0;
    text-wrap: balance;
  }
  .subs p.is-top {
    order: -1;
    margin-bottom: auto;
  }
  .line {
    display: block;
    text-shadow:
      0 0 4px rgb(0 0 0 / 0.95),
      0 1px 3px rgb(0 0 0 / 0.95),
      0 0 1px black;
  }
  .is-italic {
    font-style: italic;
  }
  .is-bold {
    font-weight: 700;
  }

  .offers {
    position: absolute;
    right: var(--edge);
    bottom: var(--space-8);
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: var(--space-3);
    transition: translate var(--dur-3) var(--ease-out);
  }
  .offers.is-raised {
    translate: 0 -96px;
  }
  .next {
    display: flex;
    gap: var(--space-4);
    max-width: min(440px, calc(100vw - 2 * var(--space-4)));
    padding: var(--space-3);
    border-radius: var(--radius-lg);
    background: var(--bg-100);
    box-shadow: inset 0 0 0 1px var(--line-strong);
    /* 12px card, 12px inset: the picture keeps the small radius. */
  }
  .next img {
    width: 152px;
    aspect-ratio: 16 / 9;
    align-self: flex-start;
    object-fit: cover;
    border-radius: var(--radius-sm);
    background: var(--bg-300);
  }
  .next-text {
    min-width: 0;
  }
  .next-text p {
    margin: 0;
  }
  .next-when {
    font-size: 13px;
    line-height: 18px;
    color: var(--ink-muted);
    font-variant-numeric: tabular-nums;
  }
  .next-name {
    font-weight: 500;
  }
  .next-text .acts {
    margin-top: var(--space-3);
  }

  .panel {
    --r-inner: calc(var(--radius-lg) - var(--space-2));
    position: absolute;
    right: var(--edge);
    bottom: calc(100% - var(--space-8));
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: minmax(200px, 300px);
    gap: var(--space-4);
    max-width: calc(100vw - 2 * var(--space-4));
    max-height: min(60vh, 480px);
    overflow: auto;
    padding: var(--space-2);
    border-radius: var(--radius-lg);
    background: var(--bg-100);
    box-shadow: inset 0 0 0 1px var(--line-strong);
  }
  .panel.is-narrow {
    display: block;
    width: 260px;
  }
  .note {
    margin: var(--space-2) 0 0;
    padding: var(--space-2);
    border-top: 1px solid var(--line);
    font-size: 13px;
    line-height: 18px;
    color: var(--ink-muted);
  }

  .sources {
    position: absolute;
    inset: 0 0 0 auto;
    display: flex;
    flex-direction: column;
    width: var(--side);
    background: var(--bg-100);
    border-left: 1px solid var(--line-strong);
    user-select: text;
  }
  .sources header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: calc(var(--space-3) + env(safe-area-inset-top)) var(--space-3) var(--space-3) var(--space-5);
    border-bottom: 1px solid var(--line);
  }
  .sources h2 {
    margin: 0;
    font-size: 16px;
    line-height: 24px;
    font-weight: 600;
  }
  .sources-body {
    flex: 1;
    overflow: auto;
    padding: var(--space-5);
    overscroll-behavior: contain;
  }

  .u-sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }

  @media (hover: none) {
    /* Phones and tablets have their own volume keys. */
    .volume {
      display: none;
    }
  }
  @media (max-width: 720px) {
    .player {
      --edge: max(var(--space-4), env(safe-area-inset-left), env(safe-area-inset-right));
    }
    .player :global(.wide-only),
    .volume,
    .total {
      display: none;
    }
    .panel {
      grid-auto-flow: row;
      grid-auto-columns: auto;
      left: var(--space-4);
      right: var(--space-4);
    }
    .panel.is-narrow {
      width: auto;
    }
    .next img {
      width: 104px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .subs,
    .offers {
      transition: none;
    }
  }
</style>
