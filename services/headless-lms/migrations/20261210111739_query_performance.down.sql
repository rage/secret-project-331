DROP VIEW credit_registration_preconditions;

CREATE VIEW credit_registration_preconditions AS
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
  credit_registration_prerequisite_met(cr) AS prerequisite_met
FROM credit_registrations cr
  JOIN credit_registration_subjects s ON s.subject_id = cr.subject_id
  LEFT JOIN verified_student_numbers vsn ON vsn.user_id = cr.user_id
  AND vsn.deleted_at IS NULL;

COMMENT ON VIEW credit_registration_preconditions IS 'The things one ledger row waits on, as they stand right now. The ledger records only that a row is pending, so this is where every surface that names the blocker, and the precondition recompute that acts on it, read the same answer.';
COMMENT ON COLUMN credit_registration_preconditions.is_withdrawn IS 'See credit_registration_subjects.is_withdrawn.';
COMMENT ON COLUMN credit_registration_preconditions.frozen_identity_stale IS 'The account has relinked to a different verified student number since this row froze its payload for import. A relink soft-deletes and re-inserts in one transaction, so has_verified_student_number stays true throughout and catches none of it.';
COMMENT ON COLUMN credit_registration_preconditions.course_code_allowed IS 'False while Suotar''s last verdict on the unit''s current course code says it does not accept it; true once it does, or when there is no verdict. Rows wait in pending while false, since every import would come back courseNotAllowed.';
COMMENT ON COLUMN credit_registration_preconditions.grade_unrecognised IS 'The mooc.fi grade could not be parsed, so completion_eligible is false until it is fixed on mooc.fi. Always false for a course module completion.';
COMMENT ON COLUMN credit_registration_preconditions.prerequisite_met IS 'See credit_registration_prerequisite_met. A row for which it is false waits in checking_enrolment.';

CREATE INDEX idx_user_chapter_locking_statuses_user_id ON user_chapter_locking_statuses(user_id);
CREATE INDEX pages_url_path_idx ON pages (url_path);
CREATE INDEX pages_course_id_idx ON pages (course_id);
CREATE INDEX exercise_tasks_exercise_slide_id_idx ON exercise_tasks (exercise_slide_id);
CREATE INDEX page_visit_datum_summary_by_courses_device_types_course_id_idx ON page_visit_datum_summary_by_courses_device_types (course_id);
CREATE INDEX page_visit_datum_summary_by_courses_countries_course_id_idx ON page_visit_datum_summary_by_courses_countries (course_id);
CREATE INDEX page_visit_datum_summary_by_courses_course_id_idx ON page_visit_datum_summary_by_courses (course_id);
CREATE INDEX course_specific_consent_form_answers_user_id_idx ON course_specific_consent_form_answers (user_id);
CREATE INDEX course_module_completions_user_id_idx ON course_module_completions (user_id);

DROP INDEX idx_chapters_course_id;
DROP INDEX idx_exercise_reset_logs_reset_for_exercise;
DROP INDEX idx_error_occurrences_created_at;
DROP INDEX idx_credit_registrations_external_completion;
