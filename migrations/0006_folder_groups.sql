-- Folders of the library that a group sees without the right to the whole library or to the catalog.
CREATE TABLE folder_groups (
  folder     TEXT NOT NULL,
  group_name TEXT NOT NULL,
  PRIMARY KEY (folder, group_name)
);
CREATE INDEX folder_groups_group_idx ON folder_groups (group_name);
