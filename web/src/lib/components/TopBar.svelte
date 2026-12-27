<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { AccountPanel, Icon, Kbd, type MenuItem } from '@aelytud/kronos-ui';
  import { people } from '$lib/state/people.svelte.js';
  import { rights } from '$lib/state/rights.svelte.js';
  import { session } from '$lib/state/session.svelte.js';

  interface Props {
    onshortcuts: () => void;
  }
  let { onshortcuts }: Props = $props();

  const path = $derived(page.url.pathname);
  const links = $derived([
    { label: 'Home', href: '/', on: path === '/' },
    ...(rights.catalog
      ? [
          { label: 'Movies', href: '/movies', on: path === '/movies' || path.startsWith('/title/movie/') },
          { label: 'Series', href: '/series', on: path === '/series' || path.startsWith('/title/series/') }
        ]
      : []),
    { label: 'My list', href: '/list', on: path === '/list' },
    { label: 'Watched', href: '/watched', on: path === '/watched' },
    ...(rights.library ? [{ label: 'Library', href: '/library', on: path === '/library' }] : [])
  ]);

  const several = $derived(people.list.length > 1);
  const to = (href: string) => (): void => void goto(href);
  const menu = $derived<MenuItem[]>([
    { separator: true },
    { label: several ? 'Switch person' : 'Add people', onSelect: to(`/people?return_to=${encodeURIComponent(path)}`) },
    { label: 'History', onSelect: to('/history') },
    // The phone's tab bar has no room for these.
    { label: 'Watched', onSelect: to('/watched') },
    { label: 'Tier list', onSelect: to('/watched?tab=tiers') },
    ...(rights.library ? [{ label: 'Library', onSelect: to('/library') }] : []),
    ...(rights.catalog ? [{ label: 'Import', onSelect: to('/import') }] : []),
    { label: 'Settings', onSelect: to('/settings') },
    ...(session.canViewAccess ? [{ label: 'Access & groups', onSelect: to('/access') }] : []),
    { label: 'API tokens', onSelect: to('/tokens') },
    { label: 'Keyboard shortcuts', shortcut: '?', onSelect: onshortcuts },
    ...(session.user && session.user.method !== 'dev'
      ? [{ separator: true }, { label: 'Sign out', onSelect: () => void session.logout() }]
      : [])
  ]);
</script>

<header class="top">
  <a class="brand" href="/" aria-label="Acheron, home">
    <img src="/logo.svg" alt="" width="28" height="28" />
    <span>Acheron</span>
  </a>
  <nav aria-label="Main">
    {#each links as link (link.href)}
      <a href={link.href} aria-current={link.on ? 'page' : undefined}>{link.label}</a>
    {/each}
  </nav>
  <!-- The search page has its own field. -->
  <a class={['search', { 'is-here': path === '/search' }]} href="/search">
    <Icon name="search" size={16} />
    <span>Search</span>
    <Kbd combo="/" />
  </a>
  <AccountPanel
    placement="topbar"
    name={(several && people.current?.name) || session.name || 'Signed in'}
    sub={several ? session.name : undefined}
    email={several ? undefined : (session.user?.email ?? undefined)}
    items={menu}
  />
</header>

<style>
  .top {
    position: sticky;
    top: 0;
    z-index: 30;
    display: flex;
    align-items: center;
    gap: var(--space-6);
    height: var(--top-height);
    padding: 0 var(--s-gutter);
    background: var(--bg-000);
    border-bottom: 1px solid var(--line);
  }
  .brand {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    font-size: 15px;
    line-height: 20px;
    font-weight: 600;
    color: var(--ink);
    text-decoration: none;
    border-radius: var(--radius-sm);
  }
  nav {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    flex: 1;
  }
  nav a {
    padding: var(--space-1) var(--space-3);
    border-radius: var(--radius-md);
    color: var(--ink-muted);
    font-weight: 500;
    text-decoration: none;
    white-space: nowrap;
  }
  nav a:hover,
  nav a[aria-current] {
    color: var(--ink);
  }
  nav a[aria-current] {
    background: var(--hover);
  }
  .search {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 200px;
    height: 32px;
    padding: 0 var(--space-2) 0 var(--space-3);
    border-radius: var(--radius-md);
    background: var(--bg-100);
    box-shadow: inset 0 0 0 1px var(--line-strong);
    color: var(--ink-muted);
    text-decoration: none;
  }
  .search.is-here {
    visibility: hidden;
  }
  .search:hover {
    box-shadow: inset 0 0 0 1px var(--control-border);
    color: var(--ink);
  }
  .search span {
    flex: 1;
  }
  @media (max-width: 960px) {
    .search {
      width: auto;
    }
    .search > :global(:last-child) {
      display: none;
    }
  }
  @media (max-width: 720px) {
    nav,
    .search {
      display: none;
    }
    .top {
      justify-content: space-between;
    }
  }
</style>
