-- `subject` is the subject of the signed-in principal; there is no users table.

CREATE TABLE progress (
  subject       TEXT NOT NULL,
  title_id      TEXT NOT NULL,
  video_id      TEXT NOT NULL,
  kind          TEXT NOT NULL CHECK (kind IN ('movie', 'series')),
  season        BIGINT,
  episode       BIGINT,
  name          TEXT NOT NULL,
  episode_name  TEXT,
  poster        TEXT,
  background    TEXT,
  position_secs DOUBLE PRECISION NOT NULL,
  duration_secs DOUBLE PRECISION NOT NULL,
  watched       BOOLEAN NOT NULL,
  binge_group   TEXT,
  updated_at    TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (subject, title_id, video_id)
);

CREATE INDEX progress_subject_updated_at_idx ON progress (subject, updated_at DESC);

-- Titles taken out of "Continue watching" until something newer than `hidden_at` is watched.
CREATE TABLE hidden_titles (
  subject   TEXT NOT NULL,
  title_id  TEXT NOT NULL,
  hidden_at TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (subject, title_id)
);

CREATE TABLE watchlist (
  subject  TEXT NOT NULL,
  title_id TEXT NOT NULL,
  title    JSONB NOT NULL,
  added_at TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (subject, title_id)
);

CREATE TABLE preferences (
  subject     TEXT PRIMARY KEY,
  preferences JSONB NOT NULL
);

CREATE TABLE library_files (
  id              UUID PRIMARY KEY,
  folder          TEXT NOT NULL,
  path            TEXT NOT NULL,
  size_bytes      BIGINT NOT NULL,
  modified_at     TIMESTAMPTZ NOT NULL,
  added_at        TIMESTAMPTZ NOT NULL,
  duration_secs   DOUBLE PRECISION,
  resolution      TEXT,
  video_codec     TEXT,
  audio_languages TEXT[] NOT NULL,
  parsed_name     TEXT NOT NULL,
  parsed_year     INTEGER,
  kind            TEXT NOT NULL CHECK (kind IN ('movie', 'series')),
  season          BIGINT,
  episode         BIGINT,
  title_id        TEXT,
  title_name      TEXT,
  title_poster    TEXT,
  match_locked    BOOLEAN NOT NULL,
  -- Not found by scans since then; hidden, and only deleted after a grace period.
  missing_since   TIMESTAMPTZ,
  UNIQUE (folder, path)
);

CREATE INDEX library_files_title_id_idx ON library_files (title_id);

CREATE TABLE api_tokens (
  id           UUID PRIMARY KEY,
  subject      TEXT NOT NULL,
  name         TEXT NOT NULL,
  -- Start of the token, to recognise it in the list.
  token_prefix TEXT NOT NULL,
  -- SHA-256, the token itself is only shown once.
  token_hash   TEXT NOT NULL UNIQUE,
  -- NULL = everything the owner may do, empty = nothing.
  scopes       TEXT[],
  principal    JSONB NOT NULL,
  created_at   TIMESTAMPTZ NOT NULL,
  expires_at   TIMESTAMPTZ,
  last_used_at TIMESTAMPTZ
);

CREATE INDEX api_tokens_subject_idx ON api_tokens (subject);

CREATE TABLE permission_groups (
  name            TEXT PRIMARY KEY,
  description     TEXT NOT NULL DEFAULT '',
  permissions     TEXT[] NOT NULL DEFAULT '{}',
  builtin         BOOLEAN NOT NULL DEFAULT FALSE,
  auto_discovered BOOLEAN NOT NULL DEFAULT FALSE,
  updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
