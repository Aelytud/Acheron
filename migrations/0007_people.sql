-- Several people behind one account. What they watch is stored under a subject of their own, see
-- `person_key` in acheron-core; the first person has the nil id and the subject of the account,
-- and a row only once the name or the colour was changed.
CREATE TABLE people (
  subject    TEXT        NOT NULL,
  id         UUID        NOT NULL,
  name       TEXT        NOT NULL,
  color      SMALLINT    NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  PRIMARY KEY (subject, id)
);
