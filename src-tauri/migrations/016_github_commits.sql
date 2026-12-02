-- The newest commits of a repository's default branch on GitHub, kept with each reading from v16
-- (docs/leer-github.md), so that DevHQ can say what the default branch held that a local copy or an
-- installed build did not: what is waiting to be pulled or installed. `commits` is a JSON array of
-- objects (commit, committed time, parents), newest first as GitHub gives them, cut at 100 with
-- `commits_more` set when the page was full. When GitHub did not give them although it gave the rest
-- (the token cannot read the repository's Contents, an empty repository), `commits_detail` says why
-- and the reading keeps its other facts. A reading made before v16 holds none of the three: DevHQ
-- did not ask, which says nothing about the branch. Rust checks each element, and that a reading not
-- read holds none of them, before writing. Only new columns, null in every row that exists: no row
-- changes.
ALTER TABLE github_readings ADD COLUMN commits TEXT
    CHECK (commits IS NULL OR (json_valid(commits) AND json_type(commits) = 'array'));
ALTER TABLE github_readings ADD COLUMN commits_more INTEGER CHECK (commits_more IN (0, 1));
ALTER TABLE github_readings ADD COLUMN commits_detail TEXT
    CHECK (length(commits_detail) BETWEEN 1 AND 1000);
