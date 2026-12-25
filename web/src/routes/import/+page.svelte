<script lang="ts">
  import { Button, Checkbox, EmptyState, FileDrop, Icon, Input, Segmented, Select, errorMessage, Swap, reveal } from '@aelytud/kronos-ui';
  import { browseApi } from '$lib/api/browse.js';
  import { personalApi } from '$lib/api/personal.js';
  import Artwork from '$lib/components/Artwork.svelte';
  import { groupViews, matchEpisodes, plain, readActivity, type Show, type Viewing } from '$lib/import/netflix.js';
  import { createLink, fromLibrary, readLibrary, readLink, type LinkCode } from '$lib/import/stremio.js';
  import type { Found } from '$lib/import/types.js';
  import type { TitleSummary } from '$lib/types/media.js';

  interface Row {
    key: string;
    name: string;
    kind: 'movie' | 'series';
    poster: string | null;
    note: string;
    on: boolean;
    /** What is sent; a title of Netflix has none until it is found. */
    found: Found | null;
    show?: Show;
    result?: string;
    failed?: boolean;
  }

  let source = $state('stremio');
  let step = $state<'choose' | 'looking' | 'list' | 'saving' | 'done'>('choose');
  let rows = $state<Row[]>([]);
  let problem = $state<string | null>(null);
  let done = $state(0);
  let total = $state(0);
  /** Leaving the page or starting over ends what is running. */
  let round = 0;
  $effect(() => () => void round++);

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
    views = [];
    problem = null;
  }

  // --- Stremio
  let link = $state<LinkCode | null>(null);
  let isLinking = $state(false);
  async function connect(): Promise<void> {
    const mine = ++round;
    isLinking = true;
    problem = null;
    try {
      const made = await createLink();
      if (mine !== round) return;
      link = made;
      const until = Date.now() + 10 * 60_000;
      let key: string | null = null;
      while (!key && Date.now() < until) {
        await new Promise((r) => setTimeout(r, 3000));
        if (mine !== round) return;
        key = await readLink(made.code);
      }
      if (mine !== round) return;
      if (!key) throw new Error('The code has run out. Start again.');
      const library = fromLibrary(await readLibrary(key));
      if (mine !== round) return;
      rows = library.map((f) => ({ key: `${f.kind}/${f.id}`, name: f.name, kind: f.kind, poster: f.poster, note: [f.inList && f.note !== 'In the library' ? 'In the library' : '', f.note].filter(Boolean).join(', '), on: true, found: f }));
      step = 'list';
    } catch (err) {
      if (mine === round) problem = errorMessage(err);
    } finally {
      if (mine === round) {
        isLinking = false;
        link = null;
      }
    }
  }

  // --- Netflix
  let views = $state.raw<Viewing[]>([]);
  const profiles = $derived([...new Set(views.map((v) => v.profile))].filter(Boolean));
  async function open(files: File[]): Promise<void> {
    if (!files[0]) return;
    problem = null;
    try {
      views = readActivity(await files[0].text());
      if (profiles.length <= 1) await look(views);
    } catch (err) {
      problem = errorMessage(err);
    }
  }
  async function look(list: Viewing[]): Promise<void> {
    const mine = ++round;
    step = 'looking';
    rows = groupViews(list).map((show) => ({ key: `${show.kind} ${show.name}`, name: show.name, kind: show.kind, poster: null, note: show.kind === 'series' ? count(new Set(show.views.map((v) => `${v.season} ${v.episode}`)).size) : 'Film', on: false, found: null, show }));
    await each(rows, async (row) => {
      const hits = await browseApi.search(row.name).catch(() => []);
      const hit = hits.find((h) => h.kind === row.kind && plain(h.name) === plain(row.name));
      if (hit) await take(row, hit);
    });
    if (mine === round) step = 'list';
  }
  const count = (n: number): string => `${n} ${n === 1 ? 'episode' : 'episodes'}`;

  async function take(row: Row, hit: TitleSummary): Promise<void> {
    const show = row.show!;
    const base = { kind: hit.kind, id: hit.id, name: hit.name, poster: hit.poster, inList: false };
    const about = hit.name + (hit.year ? ` (${hit.year})` : '');
    try {
      if (hit.kind === 'movie') row.found = { ...base, videos: [{ videoId: hit.id, watched: true, at: show.views[0]!.at }], note: '' };
      else {
        const { videos, counted, missing } = matchEpisodes(show.views, (await browseApi.title('series', hit.id)).episodes);
        if (!videos.length) return;
        row.found = { ...base, videos, note: '' };
        row.note = [count(videos.length), counted ? `${counted} counted in the order you watched` : '', missing ? `${missing} not found` : ''].filter(Boolean).join(', ');
      }
      if (row.kind === 'movie' || plain(about) !== plain(row.name)) row.note = row.kind === 'movie' ? about : `${about}, ${row.note}`;
      row.poster = hit.poster;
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
    <div class="source"><Segmented items={[{ value: 'stremio', label: 'Stremio' }, { value: 'netflix', label: 'Netflix' }]} value={source} onchange={(v) => { restart(); isLinking = false; source = v; }} /></div>
    <Swap key={`${source} ${link !== null} ${profiles.length > 1}`}>
    {#if source === 'stremio'}
      <section>
        <p>Takes over your library, where you stopped, and which films and episodes you have seen. You confirm it on the page of Stremio, so your password stays there.</p>
        {#if link}
          <div class="code">
            <span>Your code</span>
            <strong>{link.code}</strong>
            <a class="u-btn u-btn-primary" href={link.link} target="_blank" rel="noopener noreferrer"><span class="u-btn-label">Confirm at Stremio</span></a>
          </div>
          <p class="quiet" role="status">Waiting for you to confirm. This page goes on by itself.</p>
          <div><Button variant="ghost" onclick={() => { restart(); isLinking = false; }}>Cancel</Button></div>
        {:else}
          <div><Button variant="primary" loading={isLinking} onclick={() => void connect()}>Connect Stremio</Button></div>
        {/if}
      </section>
    {:else}
      <section>
        <ol>
          <li>Open <a href="https://www.netflix.com/viewingactivity" target="_blank" rel="noopener noreferrer">Viewing activity</a> at Netflix, with your profile.</li>
          <li>Choose Download all at the end of the page.</li>
          <li>Drop the file here. It is read on this device.</li>
        </ol>
        {#if profiles.length > 1}
          <Select label="Whose list" placeholder="Choose a profile" options={profiles.map((p) => ({ value: p, label: p }))} value="" onchange={(p) => void look(views.filter((v) => v.profile === p))} />
        {:else}
          <FileDrop title="Drop the file here or" hint="NetflixViewingHistory.csv" accept=".csv,text/csv" multiple={false} onfiles={(files) => void open(files)} />
        {/if}
        <p class="quiet">Netflix tells only names and days, not where you stopped. Titles are found by name, so some need your help.</p>
      </section>
    {/if}
    </Swap>
    {#if problem}<p class="is-bad" role="alert" transition:reveal>{problem}</p>{/if}
  {:else if step === 'looking' || step === 'saving'}
    <section>
      <p role="status">{step === 'looking' ? 'Looking for your titles' : 'Taking over'}: {done} of {total}</p>
      <progress max={total || 1} value={done}></progress>
      {#if step === 'looking'}<div><Button variant="ghost" onclick={restart}>Cancel</Button></div>{/if}
    </section>
  {:else if step === 'done'}
    <section>
      <p role="status">{taken} {taken === 1 ? 'title is' : 'titles are'} here now.{failed.length ? ` ${failed.length} could not be taken over.` : ''}</p>
      <div class="acts"><Button href="/" variant="primary">Go to Home</Button><Button href="/history">Open the history</Button><Button variant="ghost" onclick={restart}>Import more</Button></div>
    </section>
    {#if failed.length}<ul>{#each failed as row (row.key)}<li>{@render entry(row)}</li>{/each}</ul>{/if}
  {:else if !rows.length}
    <EmptyState align="start" title="Nothing to import" description="There are no films or series in this account.">{#snippet action()}<Button onclick={restart}>Back</Button>{/snippet}</EmptyState>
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
  .source { width: 260px; }
  ol { display: grid; gap: var(--space-2); padding-left: var(--space-5); }
  ol a { color: var(--ink); text-underline-offset: 3px; }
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
  li { display: flex; align-items: center; gap: var(--space-4); padding: var(--space-3) 0; }
  li + li { border-top: 1px solid var(--line); }
  li.wrap { flex-wrap: wrap; }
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
