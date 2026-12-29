-- Settings of mods that changed in the game. Each belongs to the profile that was deployed then, and
-- wins there over the file of the mod. `backups` in the library has the contents.
CREATE TABLE kept_settings (
    profile_id TEXT NOT NULL,
    path_key TEXT NOT NULL,
    digest TEXT NOT NULL,
    PRIMARY KEY (profile_id,path_key)
);
PRAGMA user_version=10;
