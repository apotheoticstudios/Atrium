-- Versions of mods that Atrium made, where a newer run of the same tool has made another one. Each
-- goes as soon as nothing uses it. See `replaced.rs`.
CREATE TABLE replaced (
    variant_id TEXT PRIMARY KEY NOT NULL,
    -- This and the time are as in `archives`.
    filename TEXT NOT NULL,
    added INTEGER,
    -- What the user had decided for it, as JSON, if it is from one of our own tools. This stays.
    list TEXT
);
PRAGMA user_version=16;
