-- Scenes are taken out of the videos by the server. Those of earlier versions kept black frames
-- that only some scenes of a video have; without these rows they are taken again.
DELETE FROM scene_files;
