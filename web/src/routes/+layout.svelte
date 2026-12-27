<script lang="ts">
  import '../app.css';
  import { goto, onNavigate } from '$app/navigation';
  import { page } from '$app/state';
  import { AsciiLayer, ShortcutHelp, ToastViewport, initKronosTheme, installKeyNav, pageTransition, registerHotkey } from '@aelytud/kronos-ui';
  import { onMount, type Snippet } from 'svelte';
  import TabBar from '$lib/components/TabBar.svelte';
  import TopBar from '$lib/components/TopBar.svelte';
  import { people } from '$lib/state/people.svelte.js';
  import { rights } from '$lib/state/rights.svelte.js';

  /*
   * Acheron is watched, not administered: no sidebar, no status line. A slim bar on top (tabs at
   * the bottom on phones), and the player alone on the whole window.
   */
  let { children }: { children: Snippet } = $props();

  const path = $derived(page.url.pathname);
  const bare = $derived(path.startsWith('/login') || path === '/people' || path.startsWith('/watch/'));
  /** Settings and administration stay plain, as in the other apps. */
  const plain = $derived(['/settings', '/access', '/tokens'].some((p) => path.startsWith(p)));
  let shortcuts = $state(false);

  function openSearch(): void {
    const field = document.querySelector<HTMLInputElement>('input[data-search]');
    if (field) field.select();
    else void goto('/search');
  }

  onMount(() => {
    initKronosTheme();
    const when = (): boolean => !bare;
    const go = (combo: string, href: string, label: string): (() => void) =>
      registerHotkey(combo, () => void goto(href), { label, group: 'Go to', when });
    const offs = [
      installKeyNav({ when }),
      registerHotkey('/', openSearch, { label: 'Search', group: 'Go to', when }),
      registerHotkey('mod+k', openSearch, { label: 'Search', group: 'Go to', when, inInput: true }),
      go('g h', '/', 'Home'),
      ...(rights.catalog ? [go('g m', '/movies', 'Movies'), go('g s', '/series', 'Series')] : []),
      go('g l', '/list', 'My list'),
      ...(rights.library ? [go('g f', '/library', 'Library')] : [])
    ];
    return () => offs.forEach((off) => off());
  });

  onNavigate(pageTransition);
</script>

<svelte:document onvisibilitychange={() => document.visibilityState === 'visible' && !bare && people.isStale && location.reload()} />
<svelte:head><title>Acheron</title></svelte:head>

{#if bare}
  {@render children()}
{:else}
  {#if !plain}<div class="mist" aria-hidden="true"><AsciiLayer variant="mist" cell={13} strength={0.16} speed={0.7} interactive={false} drift /></div>{/if}
  <a class="u-skip" href="#content">Skip to content</a>
  <TopBar onshortcuts={() => (shortcuts = true)} />
  <main id="content" class="u-main-row ac-page" data-nav-main>
    {@render children()}
  </main>
  <TabBar />
{/if}
<ShortcutHelp bind:open={shortcuts} />
<ToastViewport />

<style>
  /* Behind everything; glides slower than the page. */
  .mist {
    position: fixed;
    inset: var(--top-height) 0 0;
    pointer-events: none;
  }
  main {
    position: relative;
    display: block;
    min-height: calc(100dvh - var(--top-height));
    padding-bottom: calc(var(--space-12) + var(--tabs-height));
  }
</style>
