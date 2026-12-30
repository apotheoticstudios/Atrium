-- What the user chose about single NPCs, for all programs that change them. See `people.rs`.
CREATE TABLE people (
    profile_id TEXT PRIMARY KEY NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    choices TEXT NOT NULL
);
PRAGMA user_version=13;
