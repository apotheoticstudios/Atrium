-- What the user wants of a collection, from the first click on. This is how an installation goes on
-- after a restart.
CREATE TABLE collection_installs (
    -- Never used twice, since one that was cancelled can still be ending.
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- Nothing until its file is here.
    collection_id TEXT UNIQUE REFERENCES collections(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    slug TEXT,
    revision INTEGER CHECK(revision>0),
    -- Where it still has to go: into this profile, or into a new one with this name. Without
    -- either, it goes into those that have it already.
    profile_id TEXT REFERENCES profiles(id) ON DELETE SET NULL,
    new_profile TEXT,
    -- The mods that the user leaves out, as JSON.
    without TEXT NOT NULL,
    -- What to know about its mods, and about the profiles that it is in. Both are JSON.
    notes TEXT NOT NULL DEFAULT '[]',
    used TEXT NOT NULL DEFAULT '[]',
    -- Whether its profiles have everything that is installed.
    over INTEGER NOT NULL DEFAULT 0 CHECK(over IN (0,1))
);
PRAGMA user_version=11;
