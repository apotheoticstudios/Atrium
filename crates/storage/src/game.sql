-- The event that a deployment belongs to, and whether its folder is the one of Skyrim itself. Any
-- other folder stands in for Data.
ALTER TABLE deployment ADD COLUMN operation TEXT;
ALTER TABLE deployment ADD COLUMN game INTEGER NOT NULL DEFAULT 0 CHECK(game IN (0,1));
-- Files outside the library that hold what a profile says, while it is the one in the game. What
-- was there before comes back afterwards.
CREATE TABLE handed_over (
    path TEXT PRIMARY KEY NOT NULL,
    profile_id TEXT NOT NULL,
    -- The name of an INI file, plugins.txt, or saves for the folder of the saves.
    name TEXT NOT NULL,
    -- What Atrium or the game last left there. For saves, the names of the files as JSON.
    written BLOB NOT NULL,
    original BLOB
);
-- Profiles that do not share their saves with the others.
CREATE TABLE own_saves (profile_id TEXT PRIMARY KEY NOT NULL REFERENCES profiles(id) ON DELETE CASCADE);
-- Skyrim can also come from GOG or Epic.
CREATE TABLE new_installation (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    path TEXT NOT NULL,
    source TEXT NOT NULL CHECK(source IN ('demo','manual','steam','gog','epic'))
);
INSERT INTO new_installation SELECT singleton,path,source FROM game_installation;
DROP TABLE game_installation;
ALTER TABLE new_installation RENAME TO game_installation;
