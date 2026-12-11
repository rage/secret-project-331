DROP INDEX idx_exercise_answer_snapshots_user_exercise_pastes;
CREATE INDEX idx_exercise_slide_submission_shares_created_by ON exercise_slide_submission_shares(created_by);
DROP INDEX idx_exercise_slide_submission_shares_created_by_created_at;
ALTER TABLE exercise_slide_submission_shares DROP COLUMN shared_answer_passed;
COMMENT ON TABLE exercise_slide_submission_shares IS 'Shareable-link tokens for existing exercise slide submissions (the share capability behind the exercise-services client share endpoint).';

ALTER TABLE exercise_answer_snapshots
ADD COLUMN exercise_task_id UUID REFERENCES exercise_tasks(id),
  ADD COLUMN data_json JSONB;

-- Keeps one task answer per snapshot, a file answer when there is one, since the old schema serves
-- every snapshot as files; a multi-task snapshot loses the others.
UPDATE exercise_answer_snapshots AS s
SET exercise_task_id = t.exercise_task_id,
  data_json = t.data_json
FROM (
    SELECT DISTINCT ON (exercise_answer_snapshot_id) exercise_answer_snapshot_id,
      exercise_task_id,
      data_json
    FROM exercise_answer_snapshot_tasks
    ORDER BY exercise_answer_snapshot_id,
      (answer_kind = 'file') DESC,
      created_at,
      id
  ) AS t
WHERE t.exercise_answer_snapshot_id = s.id;

DELETE FROM exercise_slide_submission_shares
WHERE exercise_answer_snapshot_id IN (
    SELECT id
    FROM exercise_answer_snapshots
    WHERE exercise_task_id IS NULL
  );
DELETE FROM exercise_answer_snapshot_files AS f USING exercise_answer_snapshot_tasks AS t
WHERE t.id = f.exercise_answer_snapshot_task_id
  AND t.exercise_answer_snapshot_id IN (
    SELECT id
    FROM exercise_answer_snapshots
    WHERE exercise_task_id IS NULL
  );
DELETE FROM exercise_answer_snapshot_tasks
WHERE exercise_answer_snapshot_id IN (
    SELECT id
    FROM exercise_answer_snapshots
    WHERE exercise_task_id IS NULL
  );
DELETE FROM exercise_answer_snapshots
WHERE exercise_task_id IS NULL;

ALTER TABLE exercise_answer_snapshots
ALTER COLUMN exercise_task_id
SET NOT NULL;

ALTER TABLE exercise_answer_snapshot_files
ADD COLUMN exercise_answer_snapshot_id UUID REFERENCES exercise_answer_snapshots(id);

UPDATE exercise_answer_snapshot_files AS f
SET exercise_answer_snapshot_id = t.exercise_answer_snapshot_id
FROM exercise_answer_snapshot_tasks AS t
WHERE t.id = f.exercise_answer_snapshot_task_id;

DELETE FROM exercise_answer_snapshot_files AS f USING exercise_answer_snapshots AS s
WHERE s.id = f.exercise_answer_snapshot_id
  AND NOT EXISTS (
    SELECT 1
    FROM exercise_answer_snapshot_tasks AS t
    WHERE t.id = f.exercise_answer_snapshot_task_id
      AND t.exercise_task_id = s.exercise_task_id
  );

ALTER TABLE exercise_answer_snapshot_files
ALTER COLUMN exercise_answer_snapshot_id
SET NOT NULL,
  DROP COLUMN exercise_answer_snapshot_task_id;

CREATE INDEX idx_exercise_answer_snapshot_files_snapshot ON exercise_answer_snapshot_files (exercise_answer_snapshot_id)
WHERE deleted_at IS NULL;

DROP TABLE exercise_answer_snapshot_tasks;

COMMENT ON TABLE exercise_answer_snapshots IS 'Ungraded copies of a student''s answer stored through the exercise-services client API. Kept apart from exercise_slide_submissions so that nothing that grades, counts tries, awards points, picks peer reviews or computes completion can see them.';
COMMENT ON COLUMN exercise_answer_snapshots.exercise_task_id IS 'The task the answer is for.';
COMMENT ON COLUMN exercise_answer_snapshots.data_json IS 'The exercise service''s own JSON about the answer''s files, opaque to the host. Null when the files are the whole answer.';
COMMENT ON TABLE exercise_answer_snapshot_files IS 'The uploaded files a snapshot consists of. The answer-upload reaper spares any upload a live row here references.';
COMMENT ON COLUMN exercise_answer_snapshot_files.exercise_answer_snapshot_id IS 'The snapshot these files belong to.';
COMMENT ON COLUMN exercise_answer_snapshot_files.order_number IS 'The order the client named the files in.';
