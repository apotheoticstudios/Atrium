-- Mods that do not work together, whatever their versions and in every profile.
CREATE TABLE clashes (
    one TEXT NOT NULL,
    -- Always this way round, so that two mods have one row.
    other TEXT NOT NULL CHECK(one<other),
    PRIMARY KEY (one,other)
);
PRAGMA user_version=15;
