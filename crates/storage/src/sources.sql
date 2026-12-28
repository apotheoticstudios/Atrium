-- Where a version came from on Nexus Mods, and what the last look for an update found.
CREATE TABLE nexus_files (
    variant_id TEXT PRIMARY KEY NOT NULL REFERENCES variants(id) ON DELETE CASCADE,
    mod_id INTEGER NOT NULL CHECK(mod_id>0),
    file_id INTEGER CHECK(file_id>0),
    checked INTEGER,
    outcome TEXT,
    -- The file that the user does not want as an update.
    ignored INTEGER
);
INSERT INTO nexus_files(variant_id,mod_id,file_id)
SELECT variant_id,nexus_mod,nexus_file FROM archives WHERE nexus_mod>0 AND nexus_file>0;
ALTER TABLE archives DROP COLUMN nexus_mod;
ALTER TABLE archives DROP COLUMN nexus_file;
