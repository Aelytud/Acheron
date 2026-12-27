<script lang="ts">
  import { Button, Checkbox, EmptyState, FileDrop, Icon, Input, Segmented, Select, errorMessage, pushToast, Swap, reveal } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { replaceState } from '$app/navigation';
  import { page } from '$app/state';
  import { browseApi } from '$lib/api/browse.js';
  import { personalApi } from '$lib/api/personal.js';
  import Artwork from '$lib/components/Artwork.svelte';
  import collector from '$lib/import/anisites.collect.js?raw';
  import { bookmark, readCollected } from '$lib/import/anisites.js';
  import { takeCollected, unpack } from '$lib/import/handover.js';
  import { collect, wholeSeries } from '$lib/import/collect.js';
  import { groupRows, readFile } from '$lib/import/file.js';
  import { groupViews, matchEpisodes, plain, readActivity, type Show } from '$lib/import/netflix.js';
  import * as nuvio from '$lib/import/nuvio.js';
  import * as stremio from '$lib/import/stremio.js';
  import type { Found } from '$lib/import/types.js';
  import type { TitleSummary } from '$lib/types/media.js';

  interface Row {
    key: string;
    name: string;
    kind: 'movie' | 'series';
    poster: string | null;
    note: string;
    on: boolean;
    /** What is sent; a title known only by name has none until it is found. */
    found: Found | null;
    show?: Show;
    result?: string;
    failed?: boolean;
  }

  const SOURCES = [
    { value: 'stremio', label: 'Stremio' },
    { value: 'nuvio', label: 'Nuvio' },
    { value: 'netflix', label: 'Netflix' },
    { value: 'prime', label: 'Prime Video' },
    { value: 'aniworld', label: 'AniWorld' },
    { value: 'other', label: 'Others' }
  ];
  const LISTS = '.csv,.json,.txt,text/csv,application/json';
  let source = $state('stremio');
  let step = $state<'choose' | 'looking' | 'list' | 'saving' | 'done'>('choose');
  let rows = $state<Row[]>([]);
  let problem = $state<string | null>(null);
  let done = $state(0);
  let total = $state(0);
  /** Leaving the page or starting over ends what is running. */
  let round = 0;
  $effect(() => () => restart());

  /** Runs over a list, a few at a time. */
  async function each<T>(list: T[], work: (item: T) => Promise<void>): Promise<void> {
    const mine = round;
    const left = [...list];
    done = 0;
    total = list.length;
    await Promise.all(Array.from({ length: 4 }, async () => {
      for (let item = left.shift(); item !== undefined && mine === round; item = left.shift()) {
        await work(item);
        done++;
      }
    }));
  }
  function restart(): void {
    round++;
    step = 'choose';
    rows = [];
    link = null;
    picker = null;
    problem = null;
    isLinking = false;
    leave();
  }
  /** Where an account or a file holds several people. */
  let picker = $state.raw<{ options: { value: string; label: string }[]; pick: (value: string) => Promise<void> } | null>(null);

  // --- Accounts: Stremio and Nuvio
  const ACCOUNTS: Record<string, string> = { stremio: 'Stremio', nuvio: 'Nuvio' };
  let link = $state<stremio.LinkCode | null>(null);
  let isLinking = $state(false);
  let session: nuvio.NuvioSession | null = null;
  /** The sign-in at Nuvio ends with the reading. */
  function leave(): void {
    if (session) void nuvio.signOut(session);
    session = null;
  }
  async function confirmed<T>(made: stremio.LinkCode, read: () => Promise<T | null>): Promise<T | null> {
    const mine = round;
    link = made;
    const until = Date.now() + 10 * 60_000;
    while (Date.now() < until) {
      await new Promise((r) => setTimeout(r, 3000));
      if (mine !== round) return null;
      const got = await read();
      if (got) return got;
    }
    throw new Error('The code has run out. Start again.');
  }
  async function connect(): Promise<void> {
    const mine = ++round;
    isLinking = true;
    problem = null;
    try {
      if (source === 'stremio') {
        const made = await stremio.createLink();
        if (mine !== round) return;
        const key = await confirmed(made, () => stremio.readLink(made.code));
        if (!key || mine !== round) return;
        const library = stremio.fromLibrary(await stremio.readLibrary(key));
        if (mine === round) await look([], library);
        return;
      }
      const made = await nuvio.createLink();
      if (mine !== round) return;
      const got = await confirmed(made, () => nuvio.readLink(made));
      if (!got) return;
      session = got;
      if (mine !== round) return leave();
      const people = await nuvio.readProfiles(got);
      if (mine !== round) return;
      const read = async (profile: number) => {
        step = 'looking';
        done = total = 0;
        const { found, shows } = await nuvio.readAccount(got, profile);
        leave();
        if (mine === round) await look(shows, found);
      };
      if (people.length > 1) choose(people.map((p) => ({ value: String(p.profile_index), label: p.name || `Profile ${p.profile_index}` })), (p) => read(Number(p)));
      else await read(people[0]?.profile_index ?? 1);
    } catch (err) {
      if (mine === round) fail(err);
    } finally {
      if (mine === round) {
        isLinking = false;
        link = null;
      }
    }
  }
  function fail(err: unknown): void {
    restart();
    problem = errorMessage(err);
  }
  function choose(options: { value: string; label: string }[], work: (value: string) => Promise<void>): void {
    picker = {
      options,
      pick: async (value) => {
        const mine = round;
        try {
          await work(value);
        } catch (err) {
          if (mine === round) fail(err);
        }
      }
    };
  }

  // --- AniWorld and SerienStream: a bookmark brings the list
  const mark = $derived(bookmark(collector, page.url.origin));
  async function receive(): Promise<void> {
    const packed = takeCollected();
    if (!packed) return;
    // Loading the page again starts over. The router takes this only once it runs.
    setTimeout(() => replaceState('/import', {}));
    restart();
    source = 'aniworld';
    try {
      await look(readCollected(await unpack(packed)));
    } catch {
      fail(new Error('What the bookmark sent could not be read. Click it once more, or save the file there and drop it here.'));
    }
  }
  onMount(() => void receive());
  let isHinting = $state(false);
  async function copyMark(): Promise<void> {
    try {
      await navigator.clipboard.writeText(mark);
      pushToast({ title: 'Copied', description: 'Save it as the address of a new bookmark.', tone: 'success' });
    } catch (err) {
      pushToast({ title: 'Could not copy', description: errorMessage(err), tone: 'danger' });
    }
  }

  // --- Files: Netflix, Prime Video and others
  async function open(files: File[]): Promise<void> {
    if (!files.length) return;
    problem = null;
    try {
      const texts = await Promise.all(files.map((f) => f.text()));
      if (source === 'aniworld') return await look(texts.flatMap((t) => readCollected(t)));
      const isNetflix = source === 'netflix';
      const views = isNetflix ? texts.flatMap(readActivity) : [];
      const read = isNetflix ? [] : texts.map(readFile);
      const lines = read.flatMap((r) => r.rows);
      const { found, shows } = collect(read.flatMap((r) => r.seen));
      if (!views.length && !lines.length && !found.length && !shows.length) throw new Error('This file holds no titles that were watched.');
      const people = [...new Set([...views, ...lines].map((v) => v.profile))].filter(Boolean);
      const show = (who: string | null) => {
        const isTheirs = (v: { profile: string }) => who === null || v.profile === who;
        return look([...shows, ...groupViews(views.filter(isTheirs)), ...groupRows(lines.filter(isTheirs))], found);
      };
      if (people.length > 1) choose(people.map((p) => ({ value: p, label: p })), show);
      else await show(null);
    } catch (err) {
      problem = errorMessage(err);
    }
  }

  async function look(shows: Show[], known: Found[] = []): Promise<void> {
    const mine = ++round;
    link = null;
    isLinking = false;
    step = 'looking';
    rows = [
      ...known.map((f): Row => ({ key: `${f.kind}/${f.id}`, name: f.name, kind: f.kind, poster: f.poster, note: [f.inList && f.note !== 'In the library' ? 'In the library' : '', f.note].filter(Boolean).join(', '), on: true, found: f })),
      ...shows.map((show, i): Row => ({ key: `${i} ${show.name}`, name: show.name, kind: show.kind, poster: null, note: !show.views.length ? (show.whole ? 'All episodes' : 'In the library') : show.kind === 'series' ? count(new Set(show.views.map((v) => `${v.season} ${v.number ?? ''} ${v.episode}`)).size) : 'Film', on: false, found: null, show }))
    ];
    await each(rows.filter((r) => r.show), async (row) => {
      if (row.show?.id) await take(row, { kind: row.kind, id: row.show.id, name: row.name, poster: null, year: null });
      if (row.found) return;
      const hits = await browseApi.search(row.name).catch(() => []);
      const hit = hits.find((h) => h.kind === row.kind && plain(h.name) === plain(row.name));
      if (hit) await take(row, hit);
    });
    if (mine === round) step = 'list';
  }
  const count = (n: number): string => `${n} ${n === 1 ? 'episode' : 'episodes'}`;

  async function take(row: Row, hit: Pick<TitleSummary, 'kind' | 'id' | 'name' | 'poster' | 'year'>): Promise<void> {
    const show = row.show!;
    const base = { kind: hit.kind, id: hit.id, name: hit.name, poster: hit.poster, inList: show.inList ?? false };
    const about = hit.name + (hit.year ? ` (${hit.year})` : '');
    try {
      if (hit.kind === 'movie') row.found = { ...base, videos: show.views.slice(0, 1).map((v) => ({ videoId: hit.id, watched: true, at: v.at })), note: '' };
      else {
        const title = await browseApi.title('series', hit.id);
        base.poster ??= title.poster;
        const { videos, counted, missing } = matchEpisodes(show.views, title.episodes);
        if (!videos.length && !base.inList && !show.whole) return;
        row.found = { ...base, videos, late: show.whole ? wholeSeries(show.whole, videos) : undefined, note: '' };
        row.note = [show.whole ? 'All episodes' : videos.length ? count(videos.length) : 'In the library', counted ? `${counted} counted in the order you watched` : '', missing ? `${missing} not found` : ''].filter(Boolean).join(', ');
      }
      if (row.kind === 'movie' || plain(about) !== plain(row.name)) row.note = row.kind === 'movie' ? about : `${about}, ${row.note}`;
      row.poster = base.poster;
      row.on = true;
      asking = null;
    } catch {
      // It stays among those that were not found.
    }
  }

  // By hand: another name for a title that was not found
  let asking = $state<string | null>(null);
  let query = $state('');
  let answers = $state.raw<TitleSummary[] | null>(null);
  let isAsking = $state(false);
  function ask(row: Row): void {
    asking = asking === row.key ? null : row.key;
    query = row.name;
    answers = null;
  }
  async function find(e: SubmitEvent, row: Row): Promise<void> {
    e.preventDefault();
    if (!query.trim()) return;
    isAsking = true;
    try {
      answers = (await browseApi.search(query.trim())).filter((h) => h.kind === row.kind).slice(0, 6);
    } catch {
      answers = [];
    } finally {
      isAsking = false;
    }
  }

  // --- The list
  const ready = $derived(rows.filter((r) => r.found));
  const lost = $derived(rows.filter((r) => !r.found));
  const chosen = $derived(ready.filter((r) => r.on));
  const isAll = $derived(ready.length > 0 && chosen.length === ready.length);
  let withList = $state(true);

  async function save(): Promise<void> {
    const mine = ++round;
    step = 'saving';
    await each(chosen, async (row) => {
      const f = row.found!;
      try {
        const videos = [...f.videos];
        if (f.late) videos.push(...(await f.late((await browseApi.title(f.kind, f.id)).episodes)));
        const answer = await personalApi.importTitle(f.kind, f.id, { watchlist: withList && f.inList, videos });
        row.result = answer.saved || (withList && f.inList) ? 'Taken over' : answer.kept ? 'Already known here' : 'Nothing to take over';
      } catch (err) {
        row.failed = true;
        row.result = errorMessage(err);
      }
    });
    if (mine === round) step = 'done';
  }
  const failed = $derived(rows.filter((r) => r.failed));
  const taken = $derived(rows.filter((r) => r.result && !r.failed).length);
</script>

<svelte:head><title>Import, Acheron</title></svelte:head>

{#snippet entry(row: Row)}
  <span class="poster"><Artwork src={row.poster} title="" /></span>
  <span class="text"><strong>{row.name}</strong><span class={{ 'is-bad': row.failed }}>{row.result ?? row.note}</span></span>
{/snippet}

<div class="page">
  <header>
    <h1 class="u-page-title">Import</h1>
    <p>Bring over what you watched elsewhere. What is newer in Acheron always stays.</p>
  </header>

  {#if step === 'choose'}
    <div class="source"><Segmented items={SOURCES} value={source} onchange={(v) => { restart(); source = v; }} /></div>
    <Swap key={`${source} ${link !== null} ${picker !== null}`}>
      <section>
        {#if picker}
          <div class="who"><Select label="Whose list" placeholder="Choose a profile" options={picker.options} value="" onchange={(p) => void picker?.pick(p)} /></div>
          <div><Button variant="ghost" onclick={restart}>Cancel</Button></div>
        {:else if ACCOUNTS[source]}
          <p>Takes over your library, where you stopped, and which films and episodes you have seen. You confirm it on the page of {ACCOUNTS[source]}, so your password stays there.</p>
          {#if link}
            <div class="code">
              <span>Your code</span>
              <strong>{link.code}</strong>
              <a class="u-btn u-btn-primary" href={link.link} target="_blank" rel="noopener noreferrer"><span class="u-btn-label">Confirm at {ACCOUNTS[source]}</span></a>
            </div>
            <p class="quiet" role="status">Waiting for you to confirm. This page goes on by itself.</p>
            <div><Button variant="ghost" onclick={restart}>Cancel</Button></div>
          {:else}
            <div><Button variant="primary" loading={isLinking} onclick={() => void connect()}>Connect {ACCOUNTS[source]}</Button></div>
          {/if}
        {:else if source === 'netflix'}
          <ol>
            <li>Open <a href="https://www.netflix.com/viewingactivity" target="_blank" rel="noopener noreferrer">Viewing activity</a> at Netflix, with your profile.</li>
            <li>Choose Download all at the end of the page.</li>
            <li>Drop the file here. It is read on this device.</li>
          </ol>
          <FileDrop title="Drop the file here or" hint="NetflixViewingHistory.csv" accept=".csv,text/csv" multiple={false} onfiles={(files) => void open(files)} />
          <p class="quiet">Netflix tells only names and days, not where you stopped. Titles are found by name, so some need your help.</p>
        {:else if source === 'aniworld'}
          <p>A bookmark reads your history and your lists there and brings them here. Your password stays with them.</p>
          <ol>
            <li>Only the first time: put this button into the bookmarks bar, the line below the address of your browser. Is there no such line? Press Ctrl+Shift+B, on a Mac Cmd+Shift+B.
              <div class="browser" aria-hidden="true">
                <div class="line"><i></i><i></i><i></i><span>{page.url.host}</span></div>
                <div class="line marks"><span class="spot">Drop it here</span><b></b><b></b></div>
              </div>
              <span class="pull"><a class="u-btn u-btn-primary mark" href={mark} onclick={(e) => { e.preventDefault(); isHinting = true; }} draggable="true"><span class="u-btn-label">Collect for Acheron</span></a><span>Hold it with the mouse, pull it up onto that line and let go.</span></span>
              {#if isHinting}<p class="quiet" role="status" transition:reveal>Clicking does nothing here. Keep the mouse button down and pull it up to the bookmarks.</p>{/if}
            </li>
            <li>Open your history and sign in there.
              <span class="sites"><a class="u-btn u-btn-secondary" href="https://aniworld.to/account/watch-history" target="_blank" rel="noopener noreferrer"><span class="u-btn-label">Open AniWorld</span></a><a class="u-btn u-btn-secondary" href="https://s.to/account/watch-history" target="_blank" rel="noopener noreferrer"><span class="u-btn-label">Open SerienStream</span></a></span></li>
            <li>On that page, click Collect for Acheron in your bookmarks bar. When it is done, click Send to Acheron.</li>
          </ol>
          <p class="quiet">Pulling does not work? <button type="button" class="plain" onclick={() => void copyMark()}>Copy the bookmark</button>, make a new one by hand and paste it as its address.</p>
          <FileDrop title="Saved a file there instead? Drop it here or" hint="acheron-aniworld.to.json, in your downloads" accept=".json,application/json" multiple onfiles={(files) => void open(files)} />
          <p class="quiet">This needs a computer. Some series are divided into other seasons there, so look at the numbers before you import.</p>
        {:else if source === 'prime'}
          <ol>
            <li>Ask Amazon for <a href="https://www.amazon.de/hz/privacy-central/data-requests/preview.html" target="_blank" rel="noopener noreferrer">your data</a> and choose Prime Video. It can take some days until it is ready.</li>
            <li>Unpack what you get and look for the file with your viewing history.</li>
            <li>Drop the file here. It is read on this device.</li>
          </ol>
          <FileDrop title="Drop the file here or" hint="PrimeVideo.ViewingHistory.csv" accept={LISTS} multiple={false} onfiles={(files) => void open(files)} />
          <p class="quiet">Lists of the Watch History Exporter for Prime Video work too. Titles are found by name, so some need your help.</p>
        {:else}
          <p>For Rakuten TV, Disney+ and all others. They offer no list to download, but you can write one yourself in any spreadsheet and save it as CSV.</p>
          <pre>Title,Date,Season,Episode
Dark,2025-03-14,1,2
Inception,2025-03-20,,</pre>
          <FileDrop title="Drop your lists here or" hint="CSV or JSON" accept={LISTS} multiple onfiles={(files) => void open(files)} />
          <p class="quiet">Season and Episode may stay empty for films. The JSON files of Trakt work too.</p>
        {/if}
      </section>
    </Swap>
    {#if problem}<p class="is-bad" role="alert" transition:reveal>{problem}</p>{/if}
  {:else if step === 'looking' || step === 'saving'}
    <section>
      <p role="status">{!total ? 'Reading your account' : `${step === 'looking' ? 'Looking for your titles' : 'Taking over'}: ${done} of ${total}`}</p>
      {#if total}<progress max={total} value={done}></progress>{/if}
      {#if step === 'looking'}<div><Button variant="ghost" onclick={restart}>Cancel</Button></div>{/if}
    </section>
  {:else if step === 'done'}
    <section>
      <p role="status">{taken} {taken === 1 ? 'title is' : 'titles are'} here now.{failed.length ? ` ${failed.length} could not be taken over.` : ''}</p>
      <div class="acts"><Button href="/" variant="primary">Go to Home</Button><Button href="/history">Open the history</Button><Button variant="ghost" onclick={restart}>Import more</Button></div>
    </section>
    {#if failed.length}<ul>{#each failed as row (row.key)}<li>{@render entry(row)}</li>{/each}</ul>{/if}
  {:else if !rows.length}
    <EmptyState align="start" title="Nothing to import" description="There are no films or series in it.">{#snippet action()}<Button onclick={restart}>Back</Button>{/snippet}</EmptyState>
  {:else}
    <div class="bar">
      <Checkbox label="{chosen.length} of {ready.length} chosen" checked={isAll} onchange={(v) => ready.forEach((r) => (r.on = v))} />
      {#if ready.some((r) => r.found?.inList)}<Checkbox label="Add the library to My list" bind:checked={withList} />{/if}
      <span class="acts"><Button variant="ghost" onclick={restart}>Cancel</Button><Button variant="primary" disabled={!chosen.length} onclick={() => void save()}>Import {chosen.length}</Button></span>
    </div>
    {#if lost.length}
      <section>
        <h2 class="ac-heading">Not found by name</h2>
        <ul>
          {#each lost as row (row.key)}
            <li class="wrap">
              {@render entry(row)}
              <Button size="sm" onclick={() => ask(row)}>{asking === row.key ? 'Close' : 'Find it'}</Button>
              {#if asking === row.key}
                <form transition:reveal onsubmit={(e) => void find(e, row)}>
                  <Input aria-label="Name" bind:value={query} placeholder="Its English name" /><Button type="submit" loading={isAsking}>Search</Button>
                  {#if answers}
                    <div class="answers" transition:reveal>
                      {#each answers as hit (hit.id)}
                        <button type="button" onclick={() => void take(row, hit)}><span class="poster"><Artwork src={hit.poster} title="" /></span><span class="text"><strong>{hit.name}</strong><span>{hit.year ?? ''}</span></span><Icon name="plus" size={16} /></button>
                      {:else}<p class="quiet">Nothing found with that name.</p>{/each}
                    </div>
                  {/if}
                </form>
              {/if}
            </li>
          {/each}
        </ul>
      </section>
    {/if}
    <section>
      {#if lost.length && ready.length}<h2 class="ac-heading">Ready</h2>{/if}
      <ul>
        {#each ready as row (row.key)}
          <li><label><input type="checkbox" class="u-sr-only" bind:checked={row.on} /><span class={['box', { 'is-on': row.on }]}>{#if row.on}<Icon name="check" size={14} />{/if}</span>{@render entry(row)}</label></li>
        {/each}
      </ul>
    </section>
  {/if}
</div>

<style>
  .page { display: flex; flex-direction: column; gap: var(--space-6); max-width: 860px; padding: var(--space-8) var(--s-gutter) 0; }
  header, section { display: flex; flex-direction: column; gap: var(--space-4); }
  header { gap: var(--space-2); }
  p, ol { margin: 0; max-width: 620px; font-size: 15px; line-height: 22px; }
  header p, .quiet, .text span { color: var(--ink-muted); }
  .quiet { font-size: 14px; line-height: 20px; }
  .is-bad, .text .is-bad { color: var(--danger); }
  .source { max-width: 100%; align-self: flex-start; }
  .who { width: min(320px, 100%); }
  pre { margin: 0; padding: var(--space-4); max-width: 620px; overflow-x: auto; border-radius: var(--radius-md); background: var(--bg-100); font-family: var(--font-mono); font-size: 13px; line-height: 20px; }
  ol { display: grid; gap: var(--space-2); list-style: decimal; padding-left: var(--space-5); }
  ol a { color: var(--ink); text-underline-offset: 3px; }
  /* The kit switches dragging off for buttons. */
  ol .mark { -webkit-user-drag: element; color: white; text-decoration: none; cursor: grab; }
  .browser { max-width: 420px; margin: var(--space-3) 0; overflow: hidden; border-radius: var(--radius-md); box-shadow: inset 0 0 0 1px var(--line-strong); font-size: 13px; line-height: 20px; color: var(--ink-muted); }
  .line { display: flex; align-items: center; gap: var(--space-2); padding: var(--space-2) var(--space-3); }
  .line i { width: 8px; height: 8px; border-radius: 50%; background: var(--line-strong); }
  .line i + span { flex: 1; margin-left: var(--space-2); padding: 0 var(--space-3); border-radius: var(--radius-sm); background: var(--bg-100); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .marks { border-top: 1px solid var(--line); }
  .marks b { width: 56px; height: 8px; border-radius: var(--radius-sm); background: var(--line); }
  .spot { padding: 0 var(--space-3); border: 1px dashed var(--ink); border-radius: var(--radius-sm); color: var(--ink); }
  .pull { display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-2) var(--space-3); }
  .sites { display: flex; flex-wrap: wrap; gap: var(--space-2); margin-top: var(--space-2); }
  .sites a { text-decoration: none; }
  .plain { padding: 0; border: 0; background: none; color: var(--ink); font: inherit; text-decoration: underline; text-underline-offset: 3px; cursor: pointer; }
  .code { display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-3) var(--space-5); }
  .code strong { font-family: var(--font-mono); font-size: 32px; line-height: 40px; letter-spacing: 0.12em; }
  progress { appearance: none; width: min(420px, 100%); height: 4px; border: 0; border-radius: var(--radius-sm); background: var(--line-strong); overflow: hidden; }
  progress::-webkit-progress-bar { background: var(--line-strong); }
  progress::-webkit-progress-value { background: var(--ink); }
  progress::-moz-progress-bar { background: var(--ink); }
  .acts { display: flex; flex-wrap: wrap; gap: var(--space-2); }
  .bar { position: sticky; top: var(--top-height); z-index: 2; display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-3) var(--space-6); padding: var(--space-3) 0; border-bottom: 1px solid var(--line); background: var(--bg-000); }
  .bar .acts { margin-left: auto; }
  ul { margin: 0; padding: 0; list-style: none; }
  ul li { display: flex; align-items: center; gap: var(--space-4); padding: var(--space-3) 0; }
  ul li + li { border-top: 1px solid var(--line); }
  ul li.wrap { flex-wrap: wrap; }
  label { flex: 1; display: flex; align-items: center; gap: var(--space-4); min-width: 0; cursor: pointer; }
  .box { flex: none; display: grid; place-items: center; width: 18px; height: 18px; border-radius: var(--radius-sm); box-shadow: inset 0 0 0 1px var(--line-strong); }
  .box.is-on { background: var(--ink); color: var(--bg-000); }
  label:focus-within .box { outline: 2px solid var(--focus); outline-offset: 2px; }
  .poster { flex: none; width: 40px; }
  .text { flex: 1; display: flex; flex-direction: column; min-width: 0; font-size: 14px; line-height: 20px; }
  .text strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 15px; font-weight: 500; }
  form { flex: 1 0 100%; display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: var(--space-2); }
  .answers { grid-column: 1 / -1; display: grid; }
  .answers button { display: flex; align-items: center; gap: var(--space-4); padding: var(--space-2); border: 0; border-radius: var(--radius-md); background: none; color: var(--ink); font: inherit; text-align: left; cursor: pointer; }
  .answers button:hover { background: var(--hover); }
  .answers button:focus-visible { outline: 2px solid var(--focus); outline-offset: -2px; }
  @media (max-width: 720px) { .bar .acts { margin-left: 0; width: 100%; } .bar .acts > :global(:last-child) { flex: 1; } }
</style>
