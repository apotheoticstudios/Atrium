-- Game discovery and profile data are independent of disposable deployments.
CREATE TABLE game_installation (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    path TEXT NOT NULL,
    source TEXT NOT NULL CHECK(source IN ('demo','manual','steam'))
);
CREATE TABLE local_tools (
    id TEXT NOT NULL PRIMARY KEY,
    name TEXT NOT NULL,
    path TEXT NOT NULL UNIQUE
);
PRAGMA user_version=5;
