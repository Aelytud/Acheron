import { errorMessage } from '@aelytud/kronos-ui';
import { browseApi } from '$lib/api/browse.js';
import type { CatalogInfo, Home, TitleSummary } from '$lib/types/media.js';
import { Resource } from './resource.svelte.js';

/*
 * Kept for the whole visit: going back from a title shows the page as it was, at the same place,
 * and refreshes it quietly.
 */
export const home = new Resource<Home>();
export const loadHome = (): Promise<void> => home.load(browseApi.home);

export const catalogs = new Resource<CatalogInfo[]>();
export const loadCatalogs = (): Promise<void> => catalogs.load(browseApi.catalogs);

/** A catalog that grows page by page. */
export class CatalogList {
  items = $state.raw<TitleSummary[]>([]);
  error = $state<string | null>(null);
  busy = $state(false);
  loaded = $state(false);
  #next = $state<number | null>(0);

  constructor(
    private readonly id: string,
    private readonly genre: string | null
  ) {}

  get done(): boolean {
    return this.#next === null;
  }

  async more(): Promise<void> {
    if (this.busy || this.#next === null) return;
    this.busy = true;
    this.error = null;
    try {
      const page = await browseApi.catalog(this.id, this.genre, this.#next);
      const known = new Set(this.items.map((t) => t.id));
      this.items = [...this.items, ...page.items.filter((t) => !known.has(t.id))];
      this.#next = page.items.length > 0 ? page.nextSkip : null;
      this.loaded = true;
    } catch (err) {
      this.error = errorMessage(err);
    } finally {
      this.busy = false;
    }
  }
}

const lists = new Map<string, CatalogList>();

export function catalogList(id: string, genre: string | null): CatalogList {
  const key = `${id}\n${genre ?? ''}`;
  let list = lists.get(key);
  if (!list) lists.set(key, (list = new CatalogList(id, genre)));
  return list;
}
