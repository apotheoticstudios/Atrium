-- What the user writes about a mod, for all of its versions.
CREATE TABLE mod_details (
    mod_id TEXT PRIMARY KEY NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    -- One of the marks that the page offers.
    mark TEXT NOT NULL DEFAULT ''
);
-- What a mod was called before, so that a new version of it still finds it.
CREATE TABLE former_names (name_key TEXT PRIMARY KEY NOT NULL, mod_id TEXT NOT NULL);
-- Headings in the list of a profile. Each stands in front of a mod, or behind all of them.
CREATE TABLE sections (
    profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    name TEXT NOT NULL,
    mark TEXT NOT NULL DEFAULT '',
    closed INTEGER NOT NULL DEFAULT 0 CHECK(closed IN (0,1)),
    before_mod TEXT,
    PRIMARY KEY (profile_id,position)
);
-- Files that a profile does not take from a mod, whatever its version.
CREATE TABLE hidden_files (
    profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    mod_id TEXT NOT NULL,
    path_key TEXT NOT NULL,
    PRIMARY KEY (profile_id,mod_id,path_key)
);
-- When a version came into the library, in milliseconds since 1970. NULL if nobody noted it.
ALTER TABLE archives ADD COLUMN added INTEGER;
-- Problems that the user does not want to hear about.
CREATE TABLE silenced (
    profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    PRIMARY KEY (profile_id,key)
);
-- A search for the mod that causes a problem, as JSON. See `search.rs`. It goes with the profile
-- that it tries things in.
CREATE TABLE searches (
    trial TEXT PRIMARY KEY NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    state TEXT NOT NULL
);
