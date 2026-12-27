import { redirect } from '@sveltejs/kit';
import { session } from '$lib/state/session.svelte.js';
import { keepCollected } from '$lib/import/handover.js';
import { people } from '$lib/state/people.svelte.js';
import { choosePerson } from '$lib/state/person-cookie.js';
import { loadRights } from '$lib/state/rights.svelte.js';
import type { LayoutLoad } from './$types';

export const ssr = false;
export const prerender = false;

/*
 * Nothing of the app is drawn before the session is known. Anonymous visitors go to /login
 * before the first paint, so the shell never flashes up for someone who is not signed in.
 */
export const load: LayoutLoad = async ({ url }) => {
  if (url.pathname === '/import') keepCollected();
  if (url.pathname.startsWith('/login')) {
    // Whoever signs in next says again who they are.
    choosePerson(null);
    return {};
  }
  let user = session.user;
  try {
    user ??= await session.load();
  } catch {
    // Server unreachable: render, and let the page show the error it gets.
    return {};
  }
  if (!user) redirect(307, `/login?return_to=${encodeURIComponent(url.pathname + url.search)}`);
  // Without an answer everything still works, for the person the server takes.
  await Promise.all([loadRights(), people.list.length ? null : people.load().catch(() => {})]);
  if (people.isOpen && url.pathname !== '/people') redirect(307, `/people?return_to=${encodeURIComponent(url.pathname + url.search)}`);
  return {};
};
