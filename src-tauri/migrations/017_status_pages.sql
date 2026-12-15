-- v17 (docs/estado-en-corto.md). Two things a reading keeps from now on, null in every row that
-- exists: no row changes.
--
-- A reading of a local copy counts apart the commits only on local branches whose upstream is
-- configured but no longer exists (`unpublished_gone`): published once and, most often, merged by
-- squash, so their content may already be on the default branch. `unpublished_elsewhere` no longer
-- counts them. A reading made before v17 holds null: it did not tell them apart. Rust checks, before
-- writing, that a copy read holds the count and one not read holds none.
ALTER TABLE copy_readings ADD COLUMN unpublished_gone INTEGER
    CHECK (unpublished_gone BETWEEN 0 AND 1001);
-- A reading of a repository on GitHub keeps, when its system declares a documentation reference to
-- a Markdown page of that repository, what DevHQ read of that page on the default branch: a JSON
-- object with the page's path, the section «Estado en corto» as quoted text (at most 8 KB) or why
-- there is none. Never the rest of the page. Null when DevHQ was not asked for a page, when the
-- repository was not read, and in every reading made before v17. Rust checks it before writing.
ALTER TABLE github_readings ADD COLUMN status_page TEXT
    CHECK (status_page IS NULL OR (json_valid(status_page) AND json_type(status_page) = 'object'));
