-- What people added to the titles of the library. Kept apart from the files, so that a scan never
-- touches it.
CREATE TABLE title_edits (
  title_id   TEXT PRIMARY KEY,
  edit       JSONB NOT NULL,
  updated_at TIMESTAMPTZ NOT NULL
);

-- Pictures of library titles: taken from the video or uploaded.
CREATE TABLE title_images (
  title_id     TEXT NOT NULL,
  slot         TEXT NOT NULL CHECK (slot IN ('poster', 'background')),
  content_type TEXT NOT NULL,
  bytes        BYTEA NOT NULL,
  -- Taken by a scan; replaced by whatever a person chooses.
  automatic    BOOLEAN NOT NULL,
  updated_at   TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (title_id, slot)
);

-- "Like" and "Not for me", for the recommendations.
CREATE TABLE opinions (
  subject    TEXT NOT NULL,
  title_id   TEXT NOT NULL,
  kind       TEXT NOT NULL CHECK (kind IN ('movie', 'series')),
  liked      BOOLEAN NOT NULL,
  updated_at TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (subject, title_id)
);
