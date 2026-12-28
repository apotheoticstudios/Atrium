-- What was chosen in the installer of a version.
ALTER TABLE archives ADD COLUMN choices TEXT;
-- Installers ask whether any mod of a profile has a certain file.
CREATE INDEX files_by_path ON variant_files(path_key);
