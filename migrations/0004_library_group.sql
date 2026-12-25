-- The files on the server have a group of their own. The access group only watches the catalog.
UPDATE permission_groups
SET permissions = array_remove(permissions, 'library.read'), updated_at = now()
WHERE name = 'grp-acheron-access';

INSERT INTO permission_groups (name, description, permissions, builtin, auto_discovered)
VALUES ('grp-acheron-seafile', 'Sees and plays the videos on the server', ARRAY['media.watch', 'library.read'], FALSE, FALSE)
ON CONFLICT (name) DO UPDATE
SET permissions = ARRAY(SELECT DISTINCT unnest(permission_groups.permissions || EXCLUDED.permissions) ORDER BY 1),
    description = EXCLUDED.description, auto_discovered = FALSE, updated_at = now();
