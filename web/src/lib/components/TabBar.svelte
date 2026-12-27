<script lang="ts">
  import { page } from '$app/state';
  import { Icon, type RailIconName } from '@aelytud/kronos-ui';
  import { rights } from '$lib/state/rights.svelte.js';
  import Glyph from './Glyph.svelte';

  const path = $derived(page.url.pathname);
  const tabs = $derived<{ label: string; href: string; icon: RailIconName | null; on: boolean }[]>([
    { label: 'Home', href: '/', icon: 'home', on: path === '/' },
    ...(rights.catalog
      ? [
          { label: 'Movies', href: '/movies', icon: null, on: path === '/movies' || path.startsWith('/title/movie/') },
          { label: 'Series', href: '/series', icon: 'monitor' as const, on: path === '/series' || path.startsWith('/title/series/') }
        ]
      : [{ label: 'Library', href: '/library', icon: 'folder' as const, on: path === '/library' || path.startsWith('/title/') }]),
    { label: 'Search', href: '/search', icon: 'search', on: path === '/search' },
    { label: 'My list', href: '/list', icon: 'bookmark', on: path === '/list' }
  ]);
</script>

<nav aria-label="Main">
  {#each tabs as tab (tab.href)}
    <a href={tab.href} aria-current={tab.on ? 'page' : undefined}>
      {#if tab.icon}<Icon name={tab.icon} size={22} />{:else}<Glyph name="film" size={22} />{/if}
      <span>{tab.label}</span>
    </a>
  {/each}
</nav>

<style>
  nav {
    display: none;
  }
  @media (max-width: 720px) {
    nav {
      position: fixed;
      inset: auto 0 0;
      z-index: 30;
      display: grid;
      grid-auto-flow: column;
      grid-auto-columns: 1fr;
      height: var(--tabs-height);
      padding-bottom: env(safe-area-inset-bottom);
      background: var(--bg-000);
      border-top: 1px solid var(--line);
    }
    a {
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: var(--space-1);
      color: var(--ink-muted);
      font-size: 12px;
      line-height: 16px;
      text-decoration: none;
    }
    a[aria-current] {
      color: var(--ink);
      font-weight: 500;
    }
    a:focus-visible {
      outline-offset: -2px;
    }
  }
</style>
