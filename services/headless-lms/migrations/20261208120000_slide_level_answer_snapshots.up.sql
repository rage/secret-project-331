CREATE TABLE exercise_answer_snapshot_tasks (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE,
  exercise_answer_snapshot_id UUID NOT NULL REFERENCES exercise_answer_snapshots(id),
  exercise_task_id UUID NOT NULL REFERENCES exercise_tasks(id),
  answer_kind answer_kind NOT NULL,
  data_json JSONB,
  CONSTRAINT exercise_answer_snapshot_tasks_json_answer_has_data CHECK (
    answer_kind <> 'json'
    OR data_json IS NOT NULL
  )
);

CREATE UNIQUE INDEX idx_exercise_answer_snapshot_tasks_snapshot_task ON exercise_answer_snapshot_tasks (exercise_answer_snapshot_id, exercise_task_id, deleted_at) NULLS NOT DISTINCT;

CREATE TRIGGER set_timestamp BEFORE
UPDATE ON exercise_answer_snapshot_tasks FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();

COMMENT ON TABLE exercise_answer_snapshot_tasks IS 'The answer to one task of a snapshotted slide, stored the way exercise_task_submissions stores a submitted one.';
COMMENT ON COLUMN exercise_answer_snapshot_tasks.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN exercise_answer_snapshot_tasks.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN exercise_answer_snapshot_tasks.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN exercise_answer_snapshot_tasks.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';
COMMENT ON COLUMN exercise_answer_snapshot_tasks.exercise_answer_snapshot_id IS 'The slide-level snapshot this answer is part of.';
COMMENT ON COLUMN exercise_answer_snapshot_tasks.exercise_task_id IS 'The task this answer is for.';
COMMENT ON COLUMN exercise_answer_snapshot_tasks.answer_kind IS 'Whether the answer is the opaque blob in data_json, or the files in exercise_answer_snapshot_files with data_json holding the exercise service''s metadata about them.';
COMMENT ON COLUMN exercise_answer_snapshot_tasks.data_json IS 'The exercise service''s own JSON, opaque to the host: the whole answer for a json answer, metadata about the files for a file one.';

-- Every snapshot so far was stored through the client API, which took one task's files.
INSERT INTO exercise_answer_snapshot_tasks (
    created_at,
    updated_at,
    deleted_at,
    exercise_answer_snapshot_id,
    exercise_task_id,
    answer_kind,
    data_json
  )
SELECT s.created_at,
  s.updated_at,
  s.deleted_at,
  s.id,
  s.exercise_task_id,
  CASE
    WHEN EXISTS (
      SELECT 1
      FROM exercise_answer_snapshot_files AS f
      WHERE f.exercise_answer_snapshot_id = s.id
    ) THEN 'file'::answer_kind
    ELSE 'json'::answer_kind
  END,
  CASE
    WHEN EXISTS (
      SELECT 1
      FROM exercise_answer_snapshot_files AS f
      WHERE f.exercise_answer_snapshot_id = s.id
    ) THEN s.data_json
    ELSE COALESCE(s.data_json, 'null'::jsonb)
  END
FROM exercise_answer_snapshots AS s;

ALTER TABLE exercise_answer_snapshot_files
ADD COLUMN exercise_answer_snapshot_task_id UUID REFERENCES exercise_answer_snapshot_tasks(id);

UPDATE exercise_answer_snapshot_files AS f
SET exercise_answer_snapshot_task_id = t.id
FROM exercise_answer_snapshot_tasks AS t
WHERE t.exercise_answer_snapshot_id = f.exercise_answer_snapshot_id;

ALTER TABLE exercise_answer_snapshot_files
ALTER COLUMN exercise_answer_snapshot_task_id
SET NOT NULL,
  DROP COLUMN exercise_answer_snapshot_id;

CREATE INDEX idx_exercise_answer_snapshot_files_snapshot_task ON exercise_answer_snapshot_files (exercise_answer_snapshot_task_id)
WHERE deleted_at IS NULL;

COMMENT ON TABLE exercise_answer_snapshot_files IS 'The uploaded files of a snapshotted task answer. When the task answer''s answer_kind is ''file'', these rows are the answer itself. The answer-upload reaper spares any upload a live row here references.';
COMMENT ON COLUMN exercise_answer_snapshot_files.exercise_answer_snapshot_task_id IS 'The task answer these files belong to.';
COMMENT ON COLUMN exercise_answer_snapshot_files.order_number IS 'The order the answer named the files in.';

ALTER TABLE exercise_answer_snapshots DROP COLUMN exercise_task_id,
  DROP COLUMN data_json;

COMMENT ON TABLE exercise_answer_snapshots IS 'Ungraded copies of a student''s answer to one exercise slide, its task answers in exercise_answer_snapshot_tasks. Kept apart from exercise_slide_submissions so that nothing that grades, counts tries, awards points, picks peer reviews or computes completion can see them.';
COMMENT ON COLUMN exercise_answer_snapshots.exercise_slide_id IS 'The slide the answer is for.';

-- The paste rate limit counts deleted pastes too, which the deleted_at IS NULL index cannot serve.
CREATE INDEX idx_exercise_answer_snapshots_user_exercise_pastes ON exercise_answer_snapshots (user_id, exercise_id, created_at)
WHERE purpose = 'paste';

ALTER TABLE exercise_slide_submission_shares
ADD COLUMN shared_answer_passed BOOLEAN;

-- Judged from the sharer's standing today: when these shares were minted nothing recorded it.
UPDATE exercise_slide_submission_shares AS sh
SET shared_answer_passed = COALESCE(
    (
      SELECT ues.score_given >= e.score_maximum
      FROM exercises AS e
        JOIN user_exercise_states AS ues ON ues.exercise_id = e.id
        AND ues.user_id = sh.created_by
        AND ues.course_id = e.course_id
        AND ues.deleted_at IS NULL
      WHERE e.id = COALESCE(ess.exercise_id, eas.exercise_id)
      LIMIT 1
    ), FALSE
  )
FROM exercise_slide_submission_shares AS s
  LEFT JOIN exercise_slide_submissions AS ess ON ess.id = s.exercise_slide_submission_id
  LEFT JOIN exercise_answer_snapshots AS eas ON eas.id = s.exercise_answer_snapshot_id
WHERE s.id = sh.id;

ALTER TABLE exercise_slide_submission_shares
ALTER COLUMN shared_answer_passed
SET NOT NULL;

CREATE INDEX idx_exercise_slide_submission_shares_created_by_created_at ON exercise_slide_submission_shares (created_by, created_at);
DROP INDEX idx_exercise_slide_submission_shares_created_by;

COMMENT ON TABLE exercise_slide_submission_shares IS 'Shareable-link tokens for a student''s graded submission or ungraded paste snapshot.';
COMMENT ON COLUMN exercise_slide_submission_shares.shared_answer_passed IS 'Whether the sharer had full points on the exercise when the link was created. A link to a passing answer opens only to course staff and students who have passed the exercise themselves; a link to a failing one stays open to the course''s students even after the sharer passes.';
