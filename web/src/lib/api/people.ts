import type { People, Person } from '$lib/types/people.js';
import { api } from './client.js';

type Edited = Omit<Person, 'id'>;

export const peopleApi = {
  list: () => api.get<People>('/people'),
  add: (person: Edited) => api.post<Person>('/people', person),
  edit: (id: string, person: Edited) => api.put<Person>(`/people/${id}`, person),
  remove: (id: string) => api.delete(`/people/${id}`)
};
