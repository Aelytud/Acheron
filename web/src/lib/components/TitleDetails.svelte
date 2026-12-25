<script lang="ts">
  import { Button } from '@aelytud/kronos-ui';
  import { dateText, fileFacts, fileSize } from '$lib/format.js';
  import { genreHref, personHref } from '$lib/links.js';
  import type { TitlePage } from '$lib/types/media.js';
  import Names from './Names.svelte';

  interface Props {
    title: TitlePage;
    onsources?: () => void;
  }
  let { title, onsources }: Props = $props();

  const people = $derived(
    [
      { label: title.directors.length > 1 ? 'Directors' : 'Director', names: title.directors },
      { label: title.writers.length > 1 ? 'Writers' : 'Writer', names: title.writers },
      { label: 'Cast', names: title.cast }
    ].filter((p) => p.names.length > 0)
  );
  const facts = $derived(
    [
      { label: title.kind === 'series' ? 'First shown' : 'Released', value: title.releasedAt ? dateText(title.releasedAt) : null },
      { label: 'Country', value: title.country },
      { label: 'Awards', value: title.awards }
    ].filter((f) => f.value)
  );
  const isLocal = $derived(title.id.startsWith('local:'));
  /** A whole series would be a list of its own; the library page has it. */
  const files = $derived(title.kind === 'movie' ? title.files : []);
  const total = $derived(title.files.reduce((sum, f) => sum + f.sizeBytes, 0));
  const hasAny = $derived(people.length + facts.length + title.genres.length + title.files.length > 0);
</script>

{#if hasAny}
  <section aria-labelledby="details">
    <h2 class="ac-heading" id="details">Details</h2>
    <div class="columns">
      {#if people.length > 0}
        <dl>
          {#each people as p (p.label)}<div><dt>{p.label}</dt><dd><Names names={p.names} href={personHref} /></dd></div>{/each}
        </dl>
      {/if}
      {#if facts.length > 0 || title.genres.length > 0}
        <dl>
          {#if title.genres.length > 0}
            <div><dt>{title.genres.length > 1 ? 'Genres' : 'Genre'}</dt><dd>{#if isLocal}{title.genres.join(', ')}{:else}<Names names={title.genres} href={(g) => genreHref(title.kind, g)} />{/if}</dd></div>
          {/if}
          {#each facts as f (f.label)}<div><dt>{f.label}</dt><dd>{f.value}</dd></div>{/each}
        </dl>
      {/if}
      {#if title.files.length > 0}
        <dl>
          {#each files as file (file.id)}
            <div>
              <dt>{files.length > 1 ? 'Version on this server' : 'File on this server'}</dt>
              <dd class="file">{file.name}</dd>
              <dd class="quiet">{fileFacts(file).join(' · ')}</dd>
              <dd class="quiet">{isLocal ? `Last changed ${dateText(file.modifiedAt)}` : `Added ${dateText(file.addedAt)}`}, folder {file.folder}</dd>
            </div>
          {:else}
            <div><dt>On this server</dt><dd>{title.files.length === 1 ? '1 episode' : `${title.files.length} episodes`}, {fileSize(total)}</dd></div>
          {/each}
          {#if onsources && files.length > 1}<div><Button size="sm" icon="layers" onclick={onsources}>Choose version</Button></div>{/if}
        </dl>
      {/if}
    </div>
  </section>
{/if}

<style>
  section {
    margin: 0 var(--s-gutter);
    padding-top: var(--space-8);
    border-top: 1px solid var(--line);
  }
  .columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: var(--space-6) var(--space-12);
    margin-top: var(--space-5);
  }
  dl {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
    margin: 0;
    min-width: 0;
    max-width: 520px;
  }
  dt {
    font-size: 13px;
    line-height: 18px;
    color: var(--ink-muted);
  }
  dd {
    margin: var(--space-1) 0 0;
    line-height: 22px;
  }
  .file {
    overflow-wrap: anywhere;
  }
  .quiet {
    margin: 0;
    font-size: 13px;
    line-height: 20px;
    color: var(--ink-muted);
  }
</style>
