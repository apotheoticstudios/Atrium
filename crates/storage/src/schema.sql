-- Migration 1. Runs inside the caller's transaction, so no transaction control here.
-- The caller must enable foreign_keys on the connection before opening that transaction.

-- The 1..64 trimmed name rule applies to both variants.name and profiles.name.
CREATE TABLE variants (
    id TEXT NOT NULL PRIMARY KEY,
    mod_id TEXT NOT NULL,
    name TEXT NOT NULL
        CHECK (name = trim(name) AND length(name) BETWEEN 1 AND 64),
    version TEXT NOT NULL,
    category TEXT NOT NULL,
    author TEXT NOT NULL,
    UNIQUE (mod_id, version)
);

CREATE TABLE profiles (
    id TEXT NOT NULL PRIMARY KEY,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE
        CHECK (name = trim(name) AND length(name) BETWEEN 1 AND 64),
    revision INTEGER NOT NULL DEFAULT 1
        CHECK (typeof(revision) = 'integer' AND revision >= 1)
);

CREATE TABLE profile_mods (
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    position INTEGER NOT NULL
        CHECK (typeof(position) = 'integer' AND position >= 0),
    variant_id TEXT NOT NULL REFERENCES variants (id) ON DELETE RESTRICT,
    enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    PRIMARY KEY (profile_id, position),
    UNIQUE (profile_id, variant_id)
);

CREATE TABLE settings (
    singleton INTEGER NOT NULL PRIMARY KEY CHECK (singleton = 1),
    selected_id TEXT REFERENCES profiles (id) ON DELETE SET NULL,
    compact INTEGER NOT NULL DEFAULT 0 CHECK (compact IN (0, 1))
);

INSERT INTO settings (singleton) VALUES (1);

PRAGMA user_version = 1;
