-- An archive and each extracted file are immutable. Several versions may share a blob.
CREATE TABLE archives (
    variant_id TEXT PRIMARY KEY NOT NULL REFERENCES variants(id) ON DELETE CASCADE,
    digest TEXT NOT NULL UNIQUE CHECK(length(digest)=64),
    filename TEXT NOT NULL,
    bytes INTEGER NOT NULL CHECK(bytes>0),
    expanded_bytes INTEGER NOT NULL CHECK(expanded_bytes>=0),
    file_count INTEGER NOT NULL CHECK(file_count>0)
);
CREATE TABLE variant_files (
    variant_id TEXT NOT NULL REFERENCES archives(variant_id) ON DELETE CASCADE,
    path_key TEXT NOT NULL,
    display_path TEXT NOT NULL,
    digest TEXT NOT NULL CHECK(length(digest)=64),
    bytes INTEGER NOT NULL CHECK(bytes>=0),
    PRIMARY KEY (variant_id,path_key)
);
CREATE INDEX files_by_digest ON variant_files(digest);
CREATE INDEX profiles_by_variant ON profile_mods(variant_id);
CREATE TABLE bookmarks (
    id TEXT NOT NULL PRIMARY KEY,
    title TEXT NOT NULL,
    url TEXT NOT NULL UNIQUE
);
PRAGMA user_version=2;
