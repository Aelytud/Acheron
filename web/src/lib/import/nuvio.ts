/*
 * A Nuvio account. As with Stremio the person confirms a code on Nuvio's own page, and the sign-in
 * ends as soon as everything is read. The public key comes from Nuvio's discovery document;
 * calls and fields as in github.com/NuvioMedia/NuvioMobile.
 */
import { collect, isoTime, type Seen } from './collect.ts';
import type { LinkCode } from './stremio.js';

const HOME = 'https://api.nuvio.tv';
const PAGE = 500;

export interface NuvioLink extends LinkCode {
  key: string;
  device: string;
  nonce: string;
}
export interface NuvioSession {
  key: string;
  token: string;
}
export interface NuvioProfile {
  profile_index: number;
  name: string;
}
interface Item {
  content_id: string;
  content_type: string;
}
export interface WatchedItem extends Item {
  title?: string;
  season?: number | null;
  episode?: number | null;
  watched_at?: number;
}
/** Position and duration in milliseconds. */
export interface ProgressItem extends Item {
  season?: number | null;
  episode?: number | null;
  position?: number;
  duration?: number;
  last_watched?: number;
}
export interface ListItem extends Item {
  name?: string;
  poster?: string | null;
}

async function ask<T>(path: string, key?: string, body: unknown = {}, token = key): Promise<T> {
  try {
    const res = await fetch(HOME + path, {
      ...(key ? { method: 'POST', headers: { apikey: key, authorization: `Bearer ${token}`, 'content-type': 'application/json' }, body: JSON.stringify(body) } : {}),
      credentials: 'omit',
      referrerPolicy: 'no-referrer',
      signal: AbortSignal.timeout(30_000)
    });
    if (!res.ok) throw new Error();
    const text = await res.text();
    return (text ? JSON.parse(text) : null) as T;
  } catch {
    throw new Error('Nuvio does not answer.');
  }
}
const call = <T>(s: NuvioSession, name: string, body?: unknown): Promise<T> => ask<T>(`/rest/v1/rpc/${name}`, s.key, body, s.token);

export async function createLink(): Promise<NuvioLink> {
  const { publishable_key: key } = await ask<{ publishable_key: string }>('/.well-known/nuvio');
  const nonce = crypto.randomUUID();
  const [made] = await ask<{ device_code: string; user_code: string; verification_uri_complete: string }[]>('/rest/v1/rpc/start_device_login_session', key, {
    p_device_nonce: nonce,
    p_redirect_base_url: 'https://nuvio.tv/link',
    p_device_name: 'Acheron',
    p_device_type: 'mobile'
  });
  // It becomes a link on the page.
  if (!made?.device_code || new URL(made.verification_uri_complete).origin !== 'https://nuvio.tv') throw new Error('Nuvio sent no answer.');
  return { code: made.user_code, link: made.verification_uri_complete, key, device: made.device_code, nonce };
}

/** The session once the person has confirmed; null until then. */
export async function readLink({ key, device, nonce }: NuvioLink): Promise<NuvioSession | null> {
  const [poll] = await ask<{ status: string }[]>('/rest/v1/rpc/poll_tv_login_session', key, { p_code: device, p_device_nonce: nonce }).catch(() => [{ status: 'pending' }]);
  if (poll?.status === 'pending') return null;
  if (poll?.status !== 'approved') throw new Error('The code has run out. Start again.');
  const { access_token } = await ask<{ access_token: string }>('/functions/v1/tv-logins-exchange', key, { code: device, device_nonce: nonce });
  if (!access_token) throw new Error('Nuvio sent no answer.');
  return { key, token: access_token };
}

export const readProfiles = async (s: NuvioSession): Promise<NuvioProfile[]> => (await call<NuvioProfile[] | null>(s, 'sync_pull_profiles')) ?? [];
export const signOut = (s: NuvioSession): Promise<unknown> => ask('/auth/v1/logout?scope=local', s.key, {}, s.token).catch(() => null);

async function pages<T>(read: (page: number) => Promise<T[] | null>): Promise<T[]> {
  const out: T[] = [];
  for (let page = 0; page < 200; page++) {
    const part = (await read(page)) ?? [];
    out.push(...part);
    if (part.length < PAGE) break;
  }
  return out;
}

export async function readAccount(s: NuvioSession, profile: number): Promise<ReturnType<typeof collect>> {
  const [watched, progress, list] = await Promise.all([
    pages((page) => call<WatchedItem[]>(s, 'sync_pull_watched_items', { p_profile_id: profile, p_page: page + 1, p_page_size: PAGE })),
    call<ProgressItem[] | null>(s, 'sync_pull_watch_progress', { p_profile_id: profile }),
    pages((page) => call<ListItem[]>(s, 'sync_pull_library', { p_profile_id: profile, p_limit: PAGE, p_offset: page * PAGE }))
  ]);
  return collect(toSeen(watched, progress ?? [], list));
}

export function toSeen(watched: WatchedItem[], progress: ProgressItem[], list: ListItem[]): Seen[] {
  const kindOf = (type: string): Seen['kind'] | null => (type === 'movie' ? 'movie' : type === 'series' || type === 'tv' ? 'series' : null);
  const out: Seen[] = [];
  const add = (item: Item, rest: Omit<Seen, 'kind' | 'id'>) => {
    const kind = kindOf(item.content_type);
    if (kind) out.push({ kind, id: item.content_id, ...rest });
  };
  for (const i of list) add(i, { name: i.name ?? '', poster: i.poster, at: null });
  for (const i of watched) add(i, { name: i.title ?? '', season: i.season, episode: i.episode, at: isoTime(i.watched_at), isWhole: i.content_type !== 'movie' && i.season == null && i.episode == null });
  for (const i of progress) {
    // Shorter than a minute was only a look.
    if (!i.duration || !i.position || i.position < 60_000) continue;
    add(i, { name: '', season: i.season, episode: i.episode, at: isoTime(i.last_watched), positionSecs: i.position / 1000, durationSecs: i.duration / 1000 });
  }
  return out;
}
