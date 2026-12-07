CREATE TYPE chapter_unlock_rule AS ENUM ('lock_previous', 'points_in_previous');

ALTER TABLE courses
ADD COLUMN chapter_unlock_rule chapter_unlock_rule NOT NULL DEFAULT 'lock_previous';

COMMENT ON TYPE chapter_unlock_rule IS 'How chapters open when chapter locking is enabled. lock_previous: the student marks the previous chapter done and locks it. points_in_previous: the next chapter opens once the student has enough of the previous chapter''s points.';
COMMENT ON COLUMN courses.chapter_unlock_rule IS 'How chapters open for students. Only applies when chapter_locking_enabled is true.';

CREATE TYPE course_module_requirement_scope AS ENUM ('overall', 'per_chapter');

ALTER TABLE course_modules
ADD COLUMN chapter_unlock_points_percentage INTEGER CHECK (
    chapter_unlock_points_percentage BETWEEN 1 AND 100
  ),
  ADD COLUMN requirement_scope course_module_requirement_scope NOT NULL DEFAULT 'overall',
  ADD COLUMN chapter_points_percentage_threshold INTEGER CHECK (
    chapter_points_percentage_threshold BETWEEN 1 AND 100
  ),
  ADD COLUMN chapter_exercises_attempted_percentage_threshold INTEGER CHECK (
    chapter_exercises_attempted_percentage_threshold BETWEEN 1 AND 100
  );

ALTER TABLE course_modules DROP CONSTRAINT course_module_completion_requirements_validity,
  ADD CONSTRAINT course_module_completion_requirements_validity CHECK (
    CASE
      WHEN completion_method NOT IN ('by_requirements', 'by_exam') THEN requirement_scope = 'overall'
      AND automatic_completion_number_of_exercises_attempted_treshold IS NULL
      AND automatic_completion_number_of_points_treshold IS NULL
      AND chapter_points_percentage_threshold IS NULL
      AND chapter_exercises_attempted_percentage_threshold IS NULL
      WHEN requirement_scope = 'overall' THEN chapter_points_percentage_threshold IS NULL
      AND chapter_exercises_attempted_percentage_threshold IS NULL
      AND (
        completion_method = 'by_exam'
        OR COALESCE(
          automatic_completion_number_of_exercises_attempted_treshold,
          automatic_completion_number_of_points_treshold
        ) IS NOT NULL
      )
      ELSE automatic_completion_number_of_exercises_attempted_treshold IS NULL
      AND automatic_completion_number_of_points_treshold IS NULL
      AND COALESCE(
        chapter_points_percentage_threshold,
        chapter_exercises_attempted_percentage_threshold
      ) IS NOT NULL
    END
  );

COMMENT ON TYPE course_module_requirement_scope IS 'Whether a module''s completion requirements count over the whole module (overall) or must be met in every chapter with exercises (per_chapter).';
COMMENT ON COLUMN course_modules.chapter_unlock_points_percentage IS 'Percentage of a chapter''s points a student needs before the chapters after it open (points_in_previous) or before they may lock it (lock_previous). NULL means no points requirement; chapters can override it with unlock_points_percentage_override.';
COMMENT ON COLUMN course_modules.requirement_scope IS 'Whether the completion requirements count over the whole module or in every chapter. per_chapter uses the chapter percentage thresholds instead of the absolute module thresholds; it is overall for completion methods without requirements.';
COMMENT ON COLUMN course_modules.chapter_points_percentage_threshold IS 'With requirement_scope per_chapter, the percentage of each chapter''s points the student needs: for by_requirements to get a completion, for by_exam to take the exam. NULL otherwise or when only attempted exercises count.';
COMMENT ON COLUMN course_modules.chapter_exercises_attempted_percentage_threshold IS 'With requirement_scope per_chapter, the percentage of each chapter''s exercises the student needs to have attempted: for by_requirements to get a completion, for by_exam to take the exam. NULL otherwise or when only points count.';

ALTER TABLE chapters
ADD COLUMN unlock_points_percentage_override INTEGER CHECK (
    unlock_points_percentage_override BETWEEN 0 AND 100
  ),
  ADD COLUMN completion_points_percentage_override INTEGER CHECK (
    completion_points_percentage_override BETWEEN 0 AND 100
  );

COMMENT ON COLUMN chapters.unlock_points_percentage_override IS 'Percentage of this chapter''s points needed to open the chapters after it, or to lock it in lock_previous mode, replacing the module''s chapter_unlock_points_percentage. NULL uses the module value; 0 lifts the requirement. Ignored when the course does not lock chapters.';
COMMENT ON COLUMN chapters.completion_points_percentage_override IS 'Percentage of this chapter''s points needed for a per_chapter module''s completion, replacing the module''s chapter_points_percentage_threshold. NULL uses the module value; 0 exempts the chapter from both per-chapter rules. Ignored for overall modules.';

ALTER TABLE user_chapter_locking_statuses
ADD COLUMN locked_by_teacher BOOLEAN NOT NULL DEFAULT FALSE;

-- Only teachers logged lock actions before this column, so a not_unlocked_yet status matching
-- the latest logged action is a teacher's.
UPDATE user_chapter_locking_statuses s
SET locked_by_teacher = TRUE
FROM (
    SELECT DISTINCT ON (target_user_id, chapter_id) target_user_id,
      chapter_id,
      actor_user_id,
      status
    FROM chapter_lock_action_logs
    WHERE deleted_at IS NULL
    ORDER BY target_user_id,
      chapter_id,
      created_at DESC,
      id DESC
  ) latest
WHERE latest.target_user_id = s.user_id
  AND latest.chapter_id = s.chapter_id
  AND latest.actor_user_id IS NOT NULL
  AND latest.status = s.status
  AND s.status = 'not_unlocked_yet'
  AND s.deleted_at IS NULL;

COMMENT ON COLUMN user_chapter_locking_statuses.locked_by_teacher IS 'True when a teacher closed this chapter for the student by setting it to not_unlocked_yet. Automatic opening leaves such rows alone until a teacher sets another status.';

COMMENT ON TABLE chapter_lock_action_logs IS 'Stores chapter lock/unlock actions for students, both by teachers and by the system (actor_user_id NULL).';
