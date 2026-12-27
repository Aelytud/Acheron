<script lang="ts">
  import { page } from '$app/state';
  import { Button, ConfirmDialog, Dialog, ErrorState, Icon, Input, errorMessage, pushToast } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { peopleApi } from '$lib/api/people.js';
  import PersonBadge, { COLORS } from '$lib/components/PersonBadge.svelte';
  import { people } from '$lib/state/people.svelte.js';
  import { choosePerson, returnPath } from '$lib/state/person-cookie.js';
  import type { Person } from '$lib/types/people.js';

  let error = $state<string | null>(null);
  async function load(): Promise<void> {
    error = null;
    await people.load().catch((err: unknown) => (error = errorMessage(err)));
  }
  onMount(() => {
    if (!people.list.length) void load();
  });

  function choose(person: Person): void {
    choosePerson(person.id);
    // A fresh start: nothing of the person before may stay in memory.
    location.assign(returnPath(page.url.searchParams.get('return_to')));
  }

  let managing = $state(false);
  let isOpen = $state(false);
  let edited = $state.raw<Person | null>(null);
  let name = $state('');
  let color = $state(0);
  let saving = $state(false);
  let failed = $state<string | undefined>();
  function edit(person: Person | null): void {
    edited = person;
    name = person?.name ?? '';
    const free = COLORS.findIndex((_, i) => !people.list.some((p) => p.color === i));
    color = person?.color ?? Math.max(free, 0);
    failed = undefined;
    isOpen = true;
  }
  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (saving || !name.trim()) return;
    saving = true;
    failed = undefined;
    try {
      const body = { name: name.trim(), color };
      await (edited ? peopleApi.edit(edited.id, body) : peopleApi.add(body));
      await people.load();
      isOpen = false;
    } catch (err) {
      failed = errorMessage(err);
    } finally {
      saving = false;
    }
  }

  let asking = $state(false);
  let removing = $state(false);
  async function remove(): Promise<void> {
    if (!edited) return;
    removing = true;
    try {
      await peopleApi.remove(edited.id);
      await people.load();
      if (people.list.length < 2) managing = false;
    } catch (err) {
      pushToast({ title: 'Could not remove the person', description: errorMessage(err), tone: 'danger' });
    } finally {
      removing = asking = isOpen = false;
    }
  }
</script>

<svelte:head><title>Who is watching?, Acheron</title></svelte:head>

<main>
  {#if error && !people.list.length}
    <ErrorState title="Could not load the people" description={error} onretry={() => void load()} />
  {:else if people.list.length}
    <h1>{managing ? 'Change people' : 'Who is watching?'}</h1>
    <ul>
      {#each people.list as person (person.id)}
        <li>
          <button type="button" onclick={() => (managing ? edit(person) : choose(person))} aria-label={managing ? `Change ${person.name}` : person.name}>
            <span class="face">
              <PersonBadge name={person.name} color={person.color} />
              {#if managing}<span class="pencil"><Icon name="pencil" size={16} /></span>{/if}
            </span>
            <span class="name">{person.name}</span>
          </button>
        </li>
      {/each}
      {#if people.list.length < people.max}
        <li>
          <button type="button" onclick={() => edit(null)}>
            <span class="face add"><Icon name="plus" size={28} /></span>
            <span class="name">Add person</span>
          </button>
        </li>
      {/if}
    </ul>
    <Button variant="ghost" onclick={() => (managing = !managing)}>{managing ? 'Done' : 'Change people'}</Button>
  {/if}
</main>

<Dialog open={isOpen} title={edited ? 'Change person' : 'Add person'} maxWidth="420px" onclose={() => (isOpen = false)}>
  <form id="person" onsubmit={(e) => void save(e)}>
    <Input label="Name" maxlength={30} autocomplete="off" error={failed} bind:value={name} />
    <fieldset>
      <legend>Colour</legend>
      <div class="colors">
        {#each COLORS as label, i (label)}
          <button type="button" aria-label={label} aria-pressed={color === i} onclick={() => (color = i)}><PersonBadge {name} color={i} size={40} /></button>
        {/each}
      </div>
    </fieldset>
  </form>
  {#snippet footer()}
    {#if edited && edited.id !== people.list[0]?.id}<span class="remove"><Button variant="ghost" onclick={() => (asking = true)}>Remove</Button></span>{/if}
    <Button variant="ghost" onclick={() => (isOpen = false)}>Cancel</Button>
    <Button variant="primary" type="submit" form="person" loading={saving} disabled={!name.trim()}>Save</Button>
  {/snippet}
</Dialog>
<ConfirmDialog
  bind:open={asking}
  title="Remove {edited?.name ?? ''}?"
  description="Their history, list and settings are deleted for good."
  confirmLabel="Remove"
  tone="danger"
  loading={removing}
  onconfirm={() => void remove()}
/>

<style>
  main {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-8);
    min-height: 100dvh;
    padding: var(--space-8) var(--s-gutter);
  }
  h1 { margin: 0; font-size: 28px; line-height: 36px; font-weight: 600; letter-spacing: -0.02em; text-align: center; }
  ul {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--space-6);
    max-width: 480px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li button {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-3);
    width: 128px;
    padding: var(--space-3) 0;
    border: 0;
    border-radius: var(--radius-lg);
    background: none;
    color: var(--ink-muted);
    font: inherit;
    cursor: pointer;
  }
  li button:hover { background: var(--hover); color: var(--ink); }
  .face { position: relative; display: grid; border-radius: 50%; }
  .add { place-items: center; width: 96px; height: 96px; box-shadow: inset 0 0 0 1px var(--line-strong); }
  .pencil {
    position: absolute;
    right: 0;
    bottom: 0;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: var(--bg-000);
    box-shadow: inset 0 0 0 1px var(--line-strong);
    color: var(--ink);
  }
  .name { max-width: 100%; padding: 0 var(--space-2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  form { display: flex; flex-direction: column; gap: var(--space-4); }
  fieldset { min-width: 0; margin: 0; padding: 0; border: 0; }
  legend { margin-bottom: var(--space-2); padding: 0; font-weight: 500; }
  .colors { display: flex; flex-wrap: wrap; gap: var(--space-3); }
  .colors button { padding: 0; border: 0; border-radius: 50%; background: none; cursor: pointer; }
  .colors button[aria-pressed='true'] { box-shadow: 0 0 0 2px var(--bg-000), 0 0 0 4px var(--ink); }
  .colors button:focus-visible { outline-offset: 6px; }
  .remove { margin-right: auto; }
  @media (max-width: 480px) {
    ul { gap: var(--space-4); }
  }
</style>
