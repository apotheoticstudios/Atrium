-- One ZIP can have several versions, each with the files that were chosen in its installer.
-- SQLite cannot take UNIQUE away from a column, so this copies the table. It only works with
-- foreign keys turned off, because dropping the old table would otherwise delete every file list.
CREATE TABLE new_archives (
    variant_id TEXT PRIMARY KEY NOT NULL REFERENCES variants(id) ON DELETE CASCADE,
    digest TEXT NOT NULL CHECK(length(digest)=64),
    filename TEXT NOT NULL,
    bytes INTEGER NOT NULL CHECK(bytes>0),
    expanded_bytes INTEGER NOT NULL CHECK(expanded_bytes>=0),
    file_count INTEGER NOT NULL CHECK(file_count>0)
);
INSERT INTO new_archives(variant_id,digest,filename,bytes,expanded_bytes,file_count)
SELECT variant_id,digest,filename,bytes,expanded_bytes,file_count FROM archives;
DROP TABLE archives;
ALTER TABLE new_archives RENAME TO archives;
CREATE INDEX archives_by_digest ON archives(digest);
PRAGMA user_version=6;
