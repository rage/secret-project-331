COMMENT ON TABLE chapter_lock_action_logs IS 'Stores teacher-initiated chapter lock/unlock actions for students.';

ALTER TABLE user_chapter_locking_statuses DROP COLUMN locked_by_teacher;

ALTER TABLE chapters DROP COLUMN unlock_points_percentage_override,
  DROP COLUMN completion_points_percentage_override;

ALTER TABLE course_modules DROP CONSTRAINT course_module_completion_requirements_validity;
-- Without absolute thresholds these rows would fail the restored CHECK.
UPDATE course_modules
SET completion_method = 'not_decided'
WHERE requirement_scope = 'per_chapter'
  AND completion_method = 'by_requirements';
ALTER TABLE course_modules DROP COLUMN chapter_unlock_points_percentage,
  DROP COLUMN requirement_scope,
  DROP COLUMN chapter_points_percentage_threshold,
  DROP COLUMN chapter_exercises_attempted_percentage_threshold;
ALTER TABLE course_modules
ADD CONSTRAINT course_module_completion_requirements_validity CHECK (
    CASE
      completion_method
      WHEN 'by_requirements' THEN COALESCE(
        automatic_completion_number_of_exercises_attempted_treshold,
        automatic_completion_number_of_points_treshold
      ) IS NOT NULL
      WHEN 'by_exam' THEN TRUE
      ELSE automatic_completion_number_of_exercises_attempted_treshold IS NULL
      AND automatic_completion_number_of_points_treshold IS NULL
    END
  );
DROP TYPE course_module_requirement_scope;

ALTER TABLE courses DROP COLUMN chapter_unlock_rule;
DROP TYPE chapter_unlock_rule;
