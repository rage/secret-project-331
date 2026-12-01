ALTER TABLE exercise_repositories
ADD COLUMN refresh_all_specs BOOLEAN NOT NULL DEFAULT FALSE;
COMMENT ON COLUMN exercise_repositories.refresh_all_specs IS 'The next sync re-derives the specs of every linked exercise task, not only the outdated ones. Cleared when a sync that started after the request finishes.';
