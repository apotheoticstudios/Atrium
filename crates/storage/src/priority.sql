-- Rule endpoints refer to mod families so upgrading a version preserves its rules.
CREATE TABLE priority_rules (
    profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    earlier TEXT NOT NULL,
    later TEXT NOT NULL CHECK (later <> earlier),
    PRIMARY KEY(profile_id, earlier, later)
);
CREATE TABLE file_winners (
    profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    path_key TEXT NOT NULL,
    variant_id TEXT NOT NULL REFERENCES variants(id) ON DELETE RESTRICT,
    PRIMARY KEY(profile_id, path_key)
);
CREATE INDEX winners_by_variant ON file_winners(variant_id);
PRAGMA user_version=3;
