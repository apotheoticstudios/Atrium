-- What each of our own tools has seen of a profile the last time, and the version of its mod that it
-- made of that. See `update.rs`.
CREATE TABLE seen (
    profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    -- A digest.
    reads TEXT NOT NULL,
    -- Not there while a build is not in the profile yet.
    variant_id TEXT,
    PRIMARY KEY (profile_id,kind)
);
PRAGMA user_version=14;
