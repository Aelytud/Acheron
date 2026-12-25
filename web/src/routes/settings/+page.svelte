<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { ErrorState, PageHeader, PageLayout, Reveal, Section, Select, SettingRow, Skeleton, StickySaveBar, Switch, errorMessage, pushToast } from '@aelytud/kronos-ui';
  import { onMount } from 'svelte';
  import { personalApi } from '$lib/api/personal.js';
  import { systemApi } from '$lib/api/system.js';
  import LanguageChoice from '$lib/components/LanguageChoice.svelte';
  import SystemState from '$lib/components/SystemState.svelte';
  import { languageName } from '$lib/format.js';
  import { Resource } from '$lib/state/resource.svelte.js';
  import { session } from '$lib/state/session.svelte.js';
  import type { Instance, OwnPreferences, Preferences } from '$lib/types/system.js';

  const saved = new Resource<OwnPreferences>();
  const instance = new Resource<Instance>();
  let draft = $state<OwnPreferences | null>(null);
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
    // The language of the account is only told, not saved.
    const { accountLanguage: _, ...sent } = draft;
    try {
      saved.data = await personalApi.savePreferences(sent);
      discard();
      pushToast({ title: 'Settings saved', tone: 'success' });
    } catch (err) {
      saveError = errorMessage(err);
    } finally {
      saving = false;
    }
  }

  const SUBTITLES: { value: Preferences['subtitles']; label: string }[] = [
    { value: 'off', label: 'Off' },
    { value: 'foreign', label: 'For foreign audio' },
    { value: 'always', label: 'Always' }
  ];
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
          <LanguageChoice
            label="Audio"
            hint="The first of these languages that a title has is played. Automatic follows your account."
            automatic={{ value: 'auto', label: `Automatic, ${languageName(draft.accountLanguage)}` }}
            value={draft.audioLanguages}
            onchange={(v) => draft && (draft.audioLanguages = v)}
          />
          <SettingRow title="Subtitles" description={draft.subtitles === 'foreign' ? 'Shown when the audio is in none of your languages.' : draft.subtitles === 'off' ? 'Only forced ones are shown, for signs and foreign dialogue.' : 'Also when the audio is in one of your languages.'}>
            <Select options={SUBTITLES} value={draft.subtitles} onchange={(v) => draft && (draft.subtitles = v as Preferences['subtitles'])} />
          </SettingRow>
          <Reveal when={draft.subtitles !== 'off'}>
            <LanguageChoice
              label="Subtitle language"
              hint="The first of these languages that a title has is shown."
              automatic={{ value: '', label: 'Same as audio' }}
              value={draft.subtitleLanguages}
              onchange={(v) => draft && (draft.subtitleLanguages = v)}
            />
          </Reveal>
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
  .box > :global([role='group'] + *) {
    border-top: 1px solid var(--line);
  }
</style>
