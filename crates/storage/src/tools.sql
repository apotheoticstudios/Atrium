-- How a tool starts, and where its button goes. Positions count up from 0 without gaps.
ALTER TABLE local_tools ADD COLUMN arguments TEXT NOT NULL DEFAULT '';
ALTER TABLE local_tools ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0 CHECK(pinned IN (0,1));
ALTER TABLE local_tools ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
-- They were listed by name so far.
UPDATE local_tools SET position=listed.position
FROM (SELECT id,ROW_NUMBER() OVER (ORDER BY name COLLATE NOCASE,id)-1 AS position FROM local_tools) AS listed
WHERE listed.id=local_tools.id;
