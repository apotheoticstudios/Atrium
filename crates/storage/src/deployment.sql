-- One workspace per game. A deployment can outlive edits to its source profile.
CREATE TABLE deployment (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    folder TEXT NOT NULL,
    identity TEXT NOT NULL,
    profile_id TEXT REFERENCES profiles(id) ON DELETE RESTRICT,
    revision INTEGER,
    CHECK ((profile_id IS NULL) = (revision IS NULL))
);
CREATE TABLE managed_files (
    path_key TEXT PRIMARY KEY NOT NULL,
    path TEXT NOT NULL,
    digest TEXT NOT NULL,
    original TEXT
);
CREATE TABLE created_dirs (path TEXT PRIMARY KEY NOT NULL);
-- Released files stay protected even if the user changes folders and comes back.
CREATE TABLE releases (
    identity TEXT NOT NULL,
    path_key TEXT NOT NULL,
    path TEXT NOT NULL,
    original TEXT,
    PRIMARY KEY(identity,path_key)
);
-- A preview is single use. Only the server can issue a plan or choose its target.
CREATE TABLE deployment_plan (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    id TEXT NOT NULL UNIQUE,
    profile_id TEXT,
    revision INTEGER,
    fingerprint TEXT NOT NULL
);
CREATE TABLE deployment_operation (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    id TEXT NOT NULL UNIQUE,
    profile_id TEXT REFERENCES profiles(id) ON DELETE RESTRICT,
    paths TEXT NOT NULL
);
CREATE TABLE file_journal (id TEXT PRIMARY KEY NOT NULL, payload TEXT NOT NULL, started INTEGER NOT NULL DEFAULT 0, dirs INTEGER NOT NULL DEFAULT 0);
PRAGMA user_version=4;
