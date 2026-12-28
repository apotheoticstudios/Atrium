-- What a mod needs from others, for all of its versions. Either a mod of the library or a page of
-- Nexus Mods.
CREATE TABLE needs (
    mod_id TEXT NOT NULL,
    -- Its page on Nexus Mods says so, and not the user.
    from_page INTEGER NOT NULL CHECK(from_page IN (0,1)),
    position INTEGER NOT NULL,
    needs_mod TEXT,
    needs_nexus INTEGER CHECK(needs_nexus>0),
    name TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    CHECK((needs_mod IS NULL)<>(needs_nexus IS NULL)),
    PRIMARY KEY (mod_id,from_page,position)
);
PRAGMA user_version=9;
