import { peopleApi } from '$lib/api/people.js';
import type { People, Person } from '$lib/types/people.js';
import { chosenPerson } from './person-cookie.js';

let loaded = $state.raw<People | null>(null);

export const people = {
  get list(): Person[] {
    return loaded?.items ?? [];
  },
  get max(): number {
    return loaded?.max ?? 0;
  },
  get current(): Person | null {
    return loaded?.items.find((p) => p.id === loaded?.current) ?? null;
  },
  /** Several people, and this browser has not said yet who it is. */
  get isOpen(): boolean {
    const chosen = chosenPerson();
    return this.list.length > 1 && !this.list.some((p) => p.id === chosen);
  },
  /** Another tab has changed the person: what this one shows is not theirs. */
  get isStale(): boolean {
    const chosen = chosenPerson();
    return loaded !== null && chosen !== null && chosen !== loaded.current && loaded.items.some((p) => p.id === chosen);
  },
  async load(): Promise<void> {
    loaded = await peopleApi.list();
  }
};
