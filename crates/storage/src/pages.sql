-- The page of a site other than Nexus Mods that a version came from. Without a query, which could
-- have a key in it.
CREATE TABLE pages (
    variant_id TEXT PRIMARY KEY NOT NULL REFERENCES variants(id) ON DELETE CASCADE,
    address TEXT NOT NULL
);
PRAGMA user_version=12;
