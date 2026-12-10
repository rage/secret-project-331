CREATE INDEX idx_credit_registrations_external_completion ON credit_registrations (external_completion_id)
WHERE external_completion_id IS NOT NULL;
CREATE INDEX idx_error_occurrences_created_at ON error_occurrences (created_at)
WHERE deleted_at IS NULL;
CREATE INDEX idx_exercise_reset_logs_reset_for_exercise ON exercise_reset_logs (reset_for, exercise_id)
WHERE deleted_at IS NULL;
CREATE INDEX idx_chapters_course_id ON chapters (course_id)
WHERE deleted_at IS NULL;

-- Each is a leading prefix of another index on the same table.
DROP INDEX course_module_completions_user_id_idx;
DROP INDEX course_specific_consent_form_answers_user_id_idx;
DROP INDEX page_visit_datum_summary_by_courses_course_id_idx;
DROP INDEX page_visit_datum_summary_by_courses_countries_course_id_idx;
DROP INDEX page_visit_datum_summary_by_courses_device_types_course_id_idx;
DROP INDEX exercise_tasks_exercise_slide_id_idx;
DROP INDEX pages_course_id_idx;
DROP INDEX pages_url_path_idx;
DROP INDEX idx_user_chapter_locking_statuses_user_id;

CREATE OR REPLACE VIEW credit_registration_preconditions AS
SELECT cr.id AS credit_registration_id,
  s.is_withdrawn,
  NOT s.is_withdrawn
  AND s.fully_eligible AS completion_eligible,
  vsn.id IS NOT NULL AS has_verified_student_number,
  cr.student_number IS NOT NULL
  AND (
    vsn.student_number IS DISTINCT FROM cr.student_number
    OR vsn.sisu_person_id IS DISTINCT FROM cr.sisu_person_id
  ) AS frozen_identity_stale,
  NOT EXISTS (
    SELECT 1
    FROM course_module_suotar_configurations conf
    WHERE conf.course_module_id = cr.course_module_id
      AND conf.deleted_at IS NULL
      AND NOT conf.course_code_allowed
      AND conf.checked_course_code = TRIM(s.uh_course_code)
  )
  AND NOT EXISTS (
    SELECT 1
    FROM external_credit_target_codes code
    WHERE code.id = cr.external_credit_target_code_id
      AND NOT code.course_code_allowed
      AND code.checked_course_code = TRIM(code.uh_course_code)
  ) AS course_code_allowed,
  s.passed IS NULL AS grade_unrecognised,
  s.subject_id,
  credit_registration_prerequisite_met(cr) AS prerequisite_met,
  s.completion_date,
  s.registered_equivalent_moocfi_completion_id,
  s.takeover_starts_at
FROM credit_registrations cr
  JOIN credit_registration_subjects s ON s.subject_id = cr.subject_id
  LEFT JOIN verified_student_numbers vsn ON vsn.user_id = cr.user_id
  AND vsn.deleted_at IS NULL;

COMMENT ON COLUMN credit_registration_preconditions.completion_date IS 'See credit_registration_subjects.completion_date.';
COMMENT ON COLUMN credit_registration_preconditions.registered_equivalent_moocfi_completion_id IS 'See credit_registration_subjects.registered_equivalent_moocfi_completion_id.';
COMMENT ON COLUMN credit_registration_preconditions.takeover_starts_at IS 'See credit_registration_subjects.takeover_starts_at.';
