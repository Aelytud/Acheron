-- What a person thinks of the titles they have seen, one list per person.
CREATE TABLE tier_lists (
  subject    TEXT PRIMARY KEY,
  tiers      JSONB NOT NULL,
  -- Whoever is signed in and knows it may look at the list.
  share      UUID UNIQUE,
  -- Name of the person at the time of sharing.
  owner_name TEXT NOT NULL DEFAULT '',
  updated_at TIMESTAMPTZ NOT NULL
);
