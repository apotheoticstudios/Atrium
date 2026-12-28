-- What happened, when and why. Losing this file loses no mods and no settings.
CREATE TABLE events (
    -- Log lines name it, so a number is never used again.
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    subject TEXT NOT NULL,
    profile_id TEXT,
    revision INTEGER,
    -- The deployment in the catalogue, which knows how an interrupted one ended.
    operation TEXT,
    -- Milliseconds since 1970.
    started INTEGER NOT NULL,
    -- done, failed, cancelled, undone or stopped. NULL while it runs. Nobody knows when an event
    -- ended that was cut short.
    outcome TEXT,
    ended INTEGER,
    failure TEXT,
    -- What the user wrote about it. Such an event is never tidied away.
    note TEXT,
    details TEXT NOT NULL DEFAULT '{}',
    -- How many file changes it has.
    files INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX events_running ON events(id) WHERE outcome IS NULL;

-- Paths, labels of mods and digests, which come up again and again. Windows ignores the case of
-- paths. No foreign key refers to these, because checking one would read every change.
CREATE TABLE names (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
) STRICT;
CREATE TABLE contents (
    id INTEGER PRIMARY KEY,
    digest BLOB NOT NULL UNIQUE
) STRICT;
CREATE TABLE file_changes (
    event_id INTEGER NOT NULL REFERENCES events(id) ON DELETE CASCADE,
    path_id INTEGER NOT NULL,
    -- added, changed, removed or moved.
    kind TEXT NOT NULL,
    -- NULL if there was no file, or if nobody read it.
    before_id INTEGER,
    after_id INTEGER,
    bytes INTEGER,
    -- When the file says it was written, in milliseconds since 1970.
    written INTEGER,
    -- The mod that it came from, and the path that it moved from.
    source_id INTEGER,
    from_id INTEGER,
    PRIMARY KEY (event_id, path_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX changes_by_path ON file_changes(path_id);

-- What a profile was set to after an event, as compressed JSON. See `history.rs`.
CREATE TABLE states (
    event_id INTEGER PRIMARY KEY REFERENCES events(id) ON DELETE CASCADE,
    profile_id TEXT NOT NULL,
    state BLOB NOT NULL
) STRICT;
CREATE INDEX states_by_profile ON states(profile_id, event_id);
-- Every version that a state names, which stays here when the library no longer has it.
CREATE TABLE versions (
    id INTEGER PRIMARY KEY,
    variant_id TEXT NOT NULL UNIQUE,
    mod_id TEXT NOT NULL,
    name TEXT NOT NULL,
    version TEXT NOT NULL
) STRICT;

-- What a file held when Atrium last read it, by the numbers of its drive and itself. See
-- `preview/target.rs`.
CREATE TABLE known_files (
    drive INTEGER NOT NULL,
    number BLOB NOT NULL,
    bytes INTEGER NOT NULL,
    -- Nanoseconds since 1970.
    changed INTEGER NOT NULL,
    digest BLOB NOT NULL,
    -- The day on which this was last of use, counted from 1970.
    seen INTEGER NOT NULL,
    PRIMARY KEY (drive, number)
) STRICT, WITHOUT ROWID;

-- The files of a folder when Atrium last looked, as compressed JSON. See `runs/watch.rs`.
CREATE TABLE listings (
    folder TEXT PRIMARY KEY,
    -- Milliseconds since 1970.
    taken INTEGER NOT NULL,
    files BLOB NOT NULL
) STRICT;
-- Small settings files that no mod supplies, compressed, to show which lines changed.
CREATE TABLE texts (
    digest BLOB PRIMARY KEY,
    text BLOB NOT NULL,
    -- The day on which a file last held this, counted from 1970.
    seen INTEGER NOT NULL
) STRICT;

-- A run that nobody saw the end of yet, as JSON. See `runs.rs`.
CREATE TABLE running (
    event_id INTEGER PRIMARY KEY REFERENCES events(id) ON DELETE CASCADE,
    state TEXT NOT NULL
) STRICT;
-- What the logs and crash reports of a run say.
CREATE TABLE findings (
    id INTEGER PRIMARY KEY,
    event_id INTEGER NOT NULL REFERENCES events(id) ON DELETE CASCADE,
    -- crash, freeze, skse, log, windows or cause.
    kind TEXT NOT NULL,
    -- The file that says it.
    file TEXT NOT NULL,
    -- The same for the same problem in another run.
    key TEXT,
    -- JSON.
    data TEXT NOT NULL,
    -- The whole file, compressed. The loggers only keep a few.
    text BLOB
) STRICT;
CREATE INDEX findings_by_event ON findings(event_id);
CREATE INDEX findings_by_key ON findings(kind, key) WHERE key IS NOT NULL;
