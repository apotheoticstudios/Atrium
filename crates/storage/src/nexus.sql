-- Which file on Nexus Mods a ZIP is. Imports from before this only have it in their file name.
ALTER TABLE archives ADD COLUMN nexus_mod INTEGER;
ALTER TABLE archives ADD COLUMN nexus_file INTEGER;
PRAGMA user_version=7;
