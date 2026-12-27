import { chosenPerson } from './person-cookie.js';

const FIRST = '00000000-0000-0000-0000-000000000000';
const person = chosenPerson() ?? FIRST;
/** The page starts anew when the person changes. */
const KEY = person === FIRST ? 'acheron:recent-searches' : `acheron:recent-searches:${person}`;
const MAX = 8;

function read(): string[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    return Array.isArray(saved) ? saved.filter((q): q is string => typeof q === 'string').slice(0, MAX) : [];
  } catch {
    return [];
  }
}

let list = $state.raw<string[]>(read());

/** Searches that led to a title, newest first. Kept in this browser only. */
export const recentSearches = {
  get list(): string[] {
    return list;
  },
  add(query: string): void {
    const same = query.toLowerCase();
    this.set([query, ...list.filter((q) => q.toLowerCase() !== same)].slice(0, MAX));
  },
  clear(): void {
    this.set([]);
  },
  set(next: string[]): void {
    list = next;
    try {
      localStorage.setItem(KEY, JSON.stringify(next));
    } catch {
      // Private window: the list lives until the page is closed.
    }
  }
};
