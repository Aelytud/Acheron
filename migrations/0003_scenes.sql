-- Pictures know the point that has to stay visible, and which version of the search took them.
-- Automatic ones of an older version are taken again once.
ALTER TABLE title_images ADD COLUMN focus_x SMALLINT;
ALTER TABLE title_images ADD COLUMN focus_y SMALLINT;
ALTER TABLE title_images ADD COLUMN revision SMALLINT NOT NULL DEFAULT 1;

-- Library files that were searched for scenes, also those without any. No reference to
-- library_files: a changed file is deleted and inserted again there.
CREATE TABLE scene_files (
  file_id     UUID PRIMARY KEY,
  -- Of the file when it was searched.
  modified_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE scenes (
  file_id UUID NOT NULL REFERENCES scene_files (file_id) ON DELETE CASCADE,
  place   SMALLINT NOT NULL,
  at_secs DOUBLE PRECISION NOT NULL,
  title   TEXT,
  bytes   BYTEA NOT NULL,
  PRIMARY KEY (file_id, place)
);
