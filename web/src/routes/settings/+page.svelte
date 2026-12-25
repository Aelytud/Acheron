<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { ErrorState, PageHeader, PageLayout, Section, Select, SettingRow, Skeleton, StickySaveBar, Switch, errorMessage, pushToast } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { personalApi } from '$lib/api/personal.js';
  import { systemApi } from '$lib/api/system.js';
  import LanguageOrder from '$lib/components/LanguageOrder.svelte';
  import SystemState from '$lib/components/SystemState.svelte';
  import { Resource } from '$lib/state/resource.svelte.js';
  import { session } from '$lib/state/session.svelte.js';
  import type { Instance, Preferences } from '$lib/types/system.js';

  const saved = new Resource<Preferences>();
  const instance = new Resource<Instance>();
  let draft = $state<Preferences | null>(null);
  let saving = $state(false);
  let saveError = $state<string | null>(null);

  async function load(): Promise<void> {
    await saved.load(personalApi.preferences);
    discard();
  }
  function discard(): void {
    draft = saved.data ? { ...saved.data } : null;
    saveError = null;
  }
  onMount(() => {
    void load();
    void instance.load(systemApi.instance);
  });

  const dirty = $derived(draft !== null && saved.data !== null && JSON.stringify(draft) !== JSON.stringify(saved.data));

  async function save(): Promise<void> {
    if (!draft) return;
    saving = true;
    saveError = null;
    try {
      saved.data = await personalApi.savePreferences(draft);
      discard();
      pushToast({ title: 'Settings saved', tone: 'success' });
    } catch (err) {
      saveError = errorMessage(err);
    } finally {
      saving = false;
    }
  }

  const HEIGHTS = [
    { value: '', label: 'No limit' },
    { value: '2160', label: 'Up to 2160p' },
    { value: '1080', label: 'Up to 1080p' },
    { value: '720', label: 'Up to 720p' },
    { value: '480', label: 'Up to 480p' }
  ];

  const maySeeStatus = $derived(session.can('system.read'));
  const tab = $derived(maySeeStatus && page.url.searchParams.get('tab') === 'status' ? 'status' : 'playback');
</script>

<svelte:head><title>Settings, Acheron</title></svelte:head>

<PageLayout variant="settings">
  {#snippet header()}
    <PageHeader
      title="Settings"
      meta={instance.data ? [{ value: `Version ${instance.data.version}` }] : undefined}
      tabs={maySeeStatus ? [{ value: 'playback', label: 'Playback' }, { value: 'status', label: 'Server' }] : undefined}
      activeTab={tab}
      ontabchange={(v) => void goto(v === 'status' ? '/settings?tab=status' : '/settings', { replaceState: true, keepFocus: true, noScroll: true })}
    />
  {/snippet}

  <div class="body">
    {#if tab === 'status'}
      <SystemState />
    {:else if saved.error && !saved.data}
      <ErrorState title="Could not load your settings" description={saved.error} onretry={() => void load()} />
    {:else if !draft}
      <Skeleton lines={8} />
    {:else}
      <Section title="Languages">
        <div class="box">
          <LanguageOrder
            label="Audio"
            hint="The first language a film has is played."
            value={draft.audioLanguages}
            onchange={(v) => draft && (draft.audioLanguages = v)}
          />
          <LanguageOrder
            label="Subtitles"
            hint="Shown when the audio is in none of your languages."
            value={draft.subtitleLanguages}
            onchange={(v) => draft && (draft.subtitleLanguages = v)}
          />
          <SettingRow title="Always show subtitles" description="Also when the audio is in one of your languages.">
            <Switch label="Always show subtitles" hideLabel bind:checked={draft.subtitlesAlways} />
          </SettingRow>
        </div>
      </Section>
      <Section title="Playback">
        <div class="box">
          <SettingRow title="Play the next episode by itself" description="With a short countdown that you can cancel.">
            <Switch label="Play the next episode by itself" hideLabel bind:checked={draft.autoplayNext} />
          </SettingRow>
          <SettingRow title="Largest picture" description="A smaller picture needs less data. The server converts larger ones.">
            <Select
              options={HEIGHTS}
              value={draft.maxHeight ? String(draft.maxHeight) : ''}
              onchange={(v) => draft && (draft.maxHeight = v ? Number(v) : null)}
            />
          </SettingRow>
        </div>
      </Section>
    {/if}
  </div>

  {#snippet footer()}
    <StickySaveBar {dirty} {saving} error={saveError} onsave={save} ondiscard={discard} />
  {/snippet}
</PageLayout>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--space-8);
    max-width: 760px;
  }
  /* Between kit rows the kit draws the line itself. */
  .box {
    text-shadow: none;
  }
  .box > :global([role='group'] + *) {
    border-top: 1px solid var(--line);
  }
</style>
