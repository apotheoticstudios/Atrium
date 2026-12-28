-- Sets of mods from Nexus Mods or from a file. The library keeps the archive of each like those of mods.
CREATE TABLE collections (
    -- The digest of its archive.
    id TEXT PRIMARY KEY NOT NULL CHECK(length(id)=64),
    -- Its collection.json.
    content TEXT NOT NULL,
    -- Its name and number on Nexus Mods, if it comes from there.
    slug TEXT,
    revision INTEGER CHECK(revision>0)
);
-- What stands for each of its mods. A row is only here while that is complete in the library.
CREATE TABLE collection_mods (
    collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK(position>=0),
    variant_id TEXT NOT NULL REFERENCES variants(id) ON DELETE CASCADE,
    -- A version with those files of the mod that the collection changes.
    changes_id TEXT REFERENCES variants(id) ON DELETE CASCADE,
    PRIMARY KEY (collection_id,position)
);
-- The collections that a profile was made with. Their rules for LOOT count in it.
-- `setup` is what each put into it, as JSON. An update can tell by that what the user changed.
CREATE TABLE profile_collections (
    profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    setup TEXT NOT NULL,
    PRIMARY KEY (profile_id,collection_id)
);
-- Nexus Mods and Vortex know an archive by its MD5, which takes a while to work out.
CREATE TABLE archive_md5 (
    digest TEXT PRIMARY KEY NOT NULL CHECK(length(digest)=64),
    md5 TEXT NOT NULL CHECK(length(md5)=32)
);
