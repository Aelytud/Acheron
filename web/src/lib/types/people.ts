/** One of the people behind an account. */
export interface Person {
  id: string;
  name: string;
  /** Index of a colour, see PersonBadge. */
  color: number;
}

export interface People {
  /** The first one is the account itself. */
  items: Person[];
  current: string;
  max: number;
}
