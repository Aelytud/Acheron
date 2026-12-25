<script lang="ts">
  import { ApiError, Button, Dialog, ErrorState, Input, Segmented, Skeleton, TagInput, Textarea, errorMessage, pushToast } from '@aelytud/kronos-ui';
  import { onMount, untrack } from 'svelte';
  import { browseApi } from '$lib/api/browse.js';
  import { libraryApi } from '$lib/api/library.js';
  import type { ImageSlot, LibraryTitle, TitleEdit } from '$lib/types/library.js';
  import type { MediaKind, TitlePage } from '$lib/types/media.js';
  import PicturePicker from './PicturePicker.svelte';

  interface Props {
    kind: MediaKind;
    id: string;
    onclose: () => void;
    /** Something was saved; the dialog may still be open. */
    onchanged: () => void;
  }
  let { kind, id, onclose, onchanged }: Props = $props();

  type Tab = 'details' | ImageSlot;
  let tab = $state<Tab>('details');
  let title = $state.raw<LibraryTitle | null>(null);
  /** As everybody sees it, with the addresses of the pictures. */
  let shown = $state.raw<TitlePage | null>(null);
  let loadError = $state<string | null>(null);

  const TEXTS = ['name', 'year', 'description', 'rating', 'runtime', 'country'] as const;
  const LISTS = ['genres', 'directors', 'cast'] as const;
  type Text = (typeof TEXTS)[number];
  type List = (typeof LISTS)[number];

  let texts = $state<Record<Text, string>>({ name: '', year: '', description: '', rating: '', runtime: '', country: '' });
  let lists = $state<Record<List, string[]>>({ genres: [], directors: [], cast: [] });

  const originalText = (from: LibraryTitle, field: Text): string => String(from.original[field] ?? '');

  async function load(): Promise<void> {
    loadError = null;
    try {
      const [own, page] = await Promise.all([libraryApi.title(kind, id), browseApi.title(kind, id)]);
      const first = title === null;
      title = own;
      shown = page;
      if (!first) return;
      for (const field of TEXTS) texts[field] = String(own.edit[field] ?? originalText(own, field));
      for (const field of LISTS) lists[field] = own.edit[field].length > 0 ? own.edit[field] : own.original[field];
    } catch (err) {
      loadError = errorMessage(err);
    }
  }
  onMount(() => void untrack(load));

  /** What the field says without the change, under every field that was changed. */
  function hint(field: Text): string | undefined {
    if (!title) return undefined;
    const original = originalText(title, field);
    return original && texts[field].trim() !== original ? `Originally ${original}` : undefined;
  }

  let errors = $state<Partial<Record<Text | List, string>>>({});
  let saving = $state(false);

  async function save(): Promise<void> {
    if (!title) return;
    const from = title;
    const changed = (field: Text): string | null => {
      const value = texts[field].trim();
      return value && value !== originalText(from, field) ? value : null;
    };
    const list = (field: List): string[] => (lists[field].join('\n') === from.original[field].join('\n') ? [] : [...lists[field]]);
    const rating = changed('rating');
    const edit: TitleEdit = {
      name: changed('name'),
      year: changed('year'),
      description: changed('description'),
      rating: rating === null ? null : Number(rating.replace(',', '.')),
      runtime: changed('runtime'),
      country: changed('country'),
      genres: list('genres'),
      cast: list('cast'),
      directors: list('directors')
    };
    if (Number.isNaN(edit.rating)) {
      errors = { rating: 'A number from 0 to 10' };
      return;
    }
    saving = true;
    errors = {};
    try {
      await libraryApi.saveTitle(kind, id, edit);
      pushToast({ title: `Saved ${edit.name ?? from.original.name}`, tone: 'success' });
      onchanged();
      onclose();
    } catch (err) {
      if (err instanceof ApiError && err.errors.length > 0) errors = Object.fromEntries(err.errors.map((e) => [e.field, e.message]));
      else pushToast({ title: 'Could not save the details', description: errorMessage(err), tone: 'danger' });
    } finally {
      saving = false;
    }
  }

  async function pictureChanged(): Promise<void> {
    await load();
    onchanged();
  }
</script>

<Dialog open title="Edit title" description={shown?.name} maxWidth="640px" {onclose}>
  <div class="body">
    <Segmented
      value={tab}
      items={[{ value: 'details', label: 'Details' }, { value: 'poster', label: 'Poster' }, { value: 'background', label: 'Background' }]}
      onchange={(v) => (tab = v as Tab)}
    />
    {#if loadError && !title}
      <ErrorState title="Could not load the details" description={loadError} onretry={() => void load()} />
    {:else if !title || !shown}
      <div class="form" aria-busy="true"><Skeleton lines={3} /><Skeleton lines={5} /></div>
    {:else if tab === 'details'}
      <form id="title-details" class="form" onsubmit={(e) => { e.preventDefault(); void save(); }}>
        <div class="two">
          <Input label="Name" autocomplete="off" hint={hint('name')} error={errors.name} bind:value={texts.name} />
          <Input label="Year" autocomplete="off" hint={hint('year')} error={errors.year} bind:value={texts.year} />
        </div>
        <Textarea label="Description" rows={4} error={errors.description} bind:value={texts.description} />
        <TagInput label="Genres" placeholder="Add a genre" error={errors.genres} bind:value={lists.genres} />
        <TagInput label="Directors" placeholder="Add a name" error={errors.directors} bind:value={lists.directors} />
        <TagInput label="Cast" placeholder="Add a name" error={errors.cast} bind:value={lists.cast} />
        <div class="three">
          <Input label="Rating" inputmode="decimal" placeholder="0 to 10" autocomplete="off" hint={hint('rating')} error={errors.rating} bind:value={texts.rating} />
          <Input label="Length" placeholder="95 min" autocomplete="off" hint={hint('runtime')} error={errors.runtime} bind:value={texts.runtime} />
          <Input label="Country" autocomplete="off" hint={hint('country')} error={errors.country} bind:value={texts.country} />
        </div>
      </form>
    {:else}
      {#key tab}
        <PicturePicker {kind} {id} slot={tab} files={title.files} scenes={shown.files.flatMap((f) => f.scenes.map((s) => ({ ...s, fileId: f.id })))} state={title[tab]} current={shown[tab]} name={shown.name} onchanged={pictureChanged} />
      {/key}
    {/if}
  </div>
  {#snippet footer()}
    {#if tab === 'details'}
      <Button onclick={onclose}>Cancel</Button>
      <Button variant="primary" type="submit" form="title-details" disabled={!title} loading={saving}>Save details</Button>
    {:else}
      <Button onclick={onclose}>Done</Button>
    {/if}
  {/snippet}
</Dialog>

<style>
  .body,
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }
  /* As tall as the largest tab, so that the dialog stays where it is. */
  .body {
    min-height: min(588px, 64vh);
  }
  .two,
  .three {
    display: grid;
    align-items: start;
    gap: var(--space-3);
  }
  .two {
    grid-template-columns: minmax(0, 1fr) 120px;
  }
  .three {
    grid-template-columns: 96px 120px minmax(0, 1fr);
  }
  @media (max-width: 560px) {
    .three {
      grid-template-columns: 1fr 1fr;
    }
    .three > :global(:last-child) {
      grid-column: 1 / -1;
    }
  }
</style>
