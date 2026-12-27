<script lang="ts">
  import { Button, Combobox, Dialog, ErrorState, PeoplePicker, createRbacApi, errorMessage, groupOptions, pushToast, type ComboOption } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { api } from '$lib/api/client.js';
  import { libraryApi } from '$lib/api/library.js';
  import { Resource } from '$lib/state/resource.svelte.js';
  import type { SharedFolder } from '$lib/types/library.js';

  /** Folders of the library for groups that see nothing else. */
  let { canManage }: { canManage: boolean } = $props();

  const folders = new Resource<SharedFolder[]>();
  const load = (): Promise<void> => folders.load(libraryApi.folders);
  let known = $state.raw<ComboOption[]>([]);
  onMount(() => {
    void load();
    createRbacApi(api).directory().then((d) => (known = groupOptions(d)), () => {});
  });

  const shared = $derived((folders.data ?? []).filter((f) => f.groups.length));
  const videos = (n: number): string => `${n} ${n === 1 ? 'video' : 'videos'}`;
  const choices = $derived((folders.data ?? []).map((f) => ({ value: f.folder, label: f.folder, hint: videos(f.files) })));

  let isOpen = $state(false);
  let isNew = $state(false);
  let folder = $state<string | null>(null);
  let groups = $state<string[]>([]);
  let saving = $state(false);
  function edit(entry: SharedFolder | null): void {
    isNew = !entry;
    folder = entry?.folder ?? null;
    groups = [...(entry?.groups ?? [])];
    isOpen = true;
  }
  function pick(name: string | null): void {
    groups = [...(folders.data?.find((f) => f.folder === name)?.groups ?? [])];
  }
  async function save(): Promise<void> {
    if (!folder) return;
    saving = true;
    try {
      await libraryApi.shareFolder(folder, groups);
      isOpen = false;
      await load();
    } catch (err) {
      pushToast({ title: 'Could not share the folder', description: errorMessage(err), tone: 'danger' });
    } finally {
      saving = false;
    }
  }
</script>

<section>
  <header>
    <div>
      <h2 class="ac-heading">Shared folders</h2>
      <p>A group sees the videos of its folder, and nothing else unless it may do more.</p>
    </div>
    {#if canManage && folders.data?.length}<Button icon="plus" onclick={() => edit(null)}>Share a folder</Button>{/if}
  </header>
  {#if folders.error && !folders.data}
    <ErrorState title="Could not load the folders" description={folders.error} onretry={() => void load()} />
  {:else if shared.length}
    <ul>
      {#each shared as entry (entry.folder)}
        <li>
          <span class="text"><strong>{entry.folder}</strong><span>{entry.groups.join(', ')}</span></span>
          <span class="count">{videos(entry.files)}</span>
          {#if canManage}<Button size="sm" variant="ghost" icon="pencil" label="Change the groups of {entry.folder}" tooltip="Change groups" onclick={() => edit(entry)} />{/if}
        </li>
      {/each}
    </ul>
  {:else if folders.data}
    <p>{folders.data.length ? 'No folder is shared yet.' : 'The library is empty.'}</p>
  {/if}
</section>

<Dialog open={isOpen} title={isNew ? 'Share a folder' : (folder ?? '')} maxWidth="480px" onclose={() => (isOpen = false)}>
  <div class="form">
    {#if isNew}<Combobox label="Folder" placeholder="Choose a folder" options={choices} bind:value={folder} onchange={pick} />{/if}
    <PeoplePicker label="Groups" placeholder="Name of a group" options={known} allowCustom={!known.length} bind:value={groups} />
  </div>
  {#snippet footer()}
    <Button variant="ghost" onclick={() => (isOpen = false)}>Cancel</Button>
    <Button variant="primary" loading={saving} disabled={!folder} onclick={() => void save()}>Save</Button>
  {/snippet}
</Dialog>

<style>
  section, .form { display: flex; flex-direction: column; gap: var(--space-4); }
  section { margin-top: var(--space-8); }
  header { display: flex; flex-wrap: wrap; align-items: flex-start; justify-content: space-between; gap: var(--space-3); }
  p { margin: 0; color: var(--ink-muted); }
  ul { margin: 0; padding: 0; list-style: none; }
  li { display: flex; align-items: center; gap: var(--space-4); padding: var(--space-3) 0; }
  li + li { border-top: 1px solid var(--line); }
  .text { flex: 1; display: flex; flex-direction: column; min-width: 0; overflow-wrap: anywhere; }
  .text strong { font-weight: 500; }
  .text span, .count { color: var(--ink-muted); }
  .count { white-space: nowrap; }
</style>
