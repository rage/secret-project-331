DROP VIEW credit_registration_preconditions;
DROP VIEW credit_registration_registrable_completions;
DROP VIEW credit_registration_eligible_completions;
DROP VIEW credit_registration_subjects;
DROP FUNCTION credit_registration_takeover_starts_at(TIMESTAMP WITH TIME ZONE);

ALTER TABLE external_completions DROP COLUMN taken_over_at;
ALTER TABLE course_module_completions DROP COLUMN taken_over_at;

-- Each branch reads one table, with unit facts in scalar subqueries: a branch with a join is not
-- flattened into the union, and then a lookup by subject_id scans every completion.
CREATE VIEW credit_registration_subjects AS
SELECT cmc.id AS subject_id,
  'course_module'::text AS kind,
  cmc.user_id,
  cmc.course_module_id AS credit_unit_id,
  cmc.course_id,
  cmc.course_module_id,
  NULL::uuid AS external_credit_target_id,
  NULL::uuid AS external_completion_id,
  cmc.id AS course_module_completion_id,
  cmc.passed,
  cmc.grade,
  cmc.completion_date,
  cmc.completion_language,
  cmc.eligible_for_ects,
  cmc.passed
  AND cmc.eligible_for_ects
  AND cmc.prerequisite_modules_completed
  AND NOT cmc.needs_to_be_reviewed AS fully_eligible,
  cmc.deleted_at IS NOT NULL AS is_withdrawn,
  cmc.register_credits_via_suotar AS is_on_pipeline,
  NULL::uuid AS registered_equivalent_moocfi_completion_id,
  cmc.created_at,
  cmc.updated_at,
  cmc.updated_at AS revised_at,
  (
    SELECT cm.uh_course_code
    FROM course_modules cm
    WHERE cm.id = cmc.course_module_id
  ) AS uh_course_code,
  (
    SELECT cm.ects_credits
    FROM course_modules cm
    WHERE cm.id = cmc.course_module_id
  ) AS ects_credits,
  (
    SELECT NULLIF(TRIM(cm.completion_registration_link_override), '')
    FROM course_modules cm
    WHERE cm.id = cmc.course_module_id
  ) AS enrolment_link,
  (
    SELECT c.language_code
    FROM courses c
    WHERE c.id = cmc.course_id
  ) AS language_code,
  (
    SELECT cm.name
    FROM course_modules cm
    WHERE cm.id = cmc.course_module_id
  ) AS unit_name,
  (
    SELECT c.name
    FROM courses c
    WHERE c.id = cmc.course_id
  ) AS course_name,
  NULL::uuid AS external_credit_target_code_id
FROM course_module_completions cmc
UNION ALL
SELECT ec.id AS subject_id,
  'mooc_fi'::text AS kind,
  ec.user_id,
  ec.external_credit_target_code_id AS credit_unit_id,
  NULL::uuid AS course_id,
  NULL::uuid AS course_module_id,
  ec.external_credit_target_id,
  ec.id AS external_completion_id,
  NULL::uuid AS course_module_completion_id,
  ec.passed,
  ec.grade,
  ec.completion_date,
  COALESCE(
    ec.completion_language,
    (
      SELECT t.language_code
      FROM external_credit_targets t
      WHERE t.id = ec.external_credit_target_id
    )
  ) AS completion_language,
  ec.eligible_for_ects,
  ec.passed IS TRUE
  AND ec.eligible_for_ects AS fully_eligible,
  ec.deleted_at IS NOT NULL
  OR ec.upstream_missing_at IS NOT NULL
  OR ec.registered_upstream_at IS NOT NULL
  OR moocfi_registered_equivalent(ec) IS NOT NULL
  OR EXISTS (
    SELECT 1
    FROM external_credit_targets t
    WHERE t.id = ec.external_credit_target_id
      AND (
        ec.completion_date < t.delegated_at
        OR t.deleted_at IS NOT NULL
      )
  )
  OR EXISTS (
    SELECT 1
    FROM external_credit_target_codes code
    WHERE code.id = ec.external_credit_target_code_id
      AND (
        code.deleted_at IS NOT NULL
        OR (
          code.minimum_tier IS NOT NULL
          AND (ec.tier >= code.minimum_tier) IS NOT TRUE
        )
      )
  ) AS is_withdrawn,
  TRUE AS is_on_pipeline,
  moocfi_registered_equivalent(ec) AS registered_equivalent_moocfi_completion_id,
  ec.created_at,
  ec.updated_at,
  ec.revised_at,
  (
    SELECT code.uh_course_code
    FROM external_credit_target_codes code
    WHERE code.id = ec.external_credit_target_code_id
  ) AS uh_course_code,
  (
    SELECT code.ects_credits
    FROM external_credit_target_codes code
    WHERE code.id = ec.external_credit_target_code_id
  ) AS ects_credits,
  (
    SELECT NULLIF(TRIM(code.enrolment_link), '')
    FROM external_credit_target_codes code
    WHERE code.id = ec.external_credit_target_code_id
  ) AS enrolment_link,
  (
    SELECT t.language_code
    FROM external_credit_targets t
    WHERE t.id = ec.external_credit_target_id
  ) AS language_code,
  (
    SELECT code.name
    FROM external_credit_target_codes code
    WHERE code.id = ec.external_credit_target_code_id
  ) AS unit_name,
  (
    SELECT t.name
    FROM external_credit_targets t
    WHERE t.id = ec.external_credit_target_id
  ) AS course_name,
  ec.external_credit_target_code_id
FROM external_completions ec;

COMMENT ON VIEW credit_registration_subjects IS 'Every completion a ledger row can register, course module completions and mooc.fi completions alike, with the facts of the completion and of the unit (module or mooc.fi code) it registers for. Ledger rows join it on subject_id.';
COMMENT ON COLUMN credit_registration_subjects.kind IS '''course_module'' or ''mooc_fi''.';
COMMENT ON COLUMN credit_registration_subjects.passed IS 'NULL for a mooc.fi completion whose grade was not recognised.';
COMMENT ON COLUMN credit_registration_subjects.fully_eligible IS 'Passed and ECTS-eligible, and for a course module completion also not waiting on a prerequisite module or a suspected-cheating review.';
COMMENT ON COLUMN credit_registration_subjects.is_withdrawn IS 'The completion is no longer ours to register: deleted, or for mooc.fi also gone upstream, registered under the code by another organization or through a registered equivalent, dated before the cutoff, on a deleted target or code, or with a tier below the code''s minimum. Withdrawal cancels rows not yet submitted.';
COMMENT ON COLUMN credit_registration_subjects.is_on_pipeline IS 'Registered by this pipeline rather than the pull path. Always true for mooc.fi completions: the pull already excludes everything at or after the cutoff.';
COMMENT ON COLUMN credit_registration_subjects.registered_equivalent_moocfi_completion_id IS 'See moocfi_registered_equivalent. Always NULL for a course module completion.';
COMMENT ON COLUMN credit_registration_subjects.revised_at IS 'When the completion last changed in a way that could matter to its registration. For a course module completion its updated_at.';
COMMENT ON COLUMN credit_registration_subjects.unit_name IS 'The module''s name, or the mooc.fi code''s.';
COMMENT ON COLUMN credit_registration_subjects.course_name IS 'The course''s name, or the mooc.fi target''s.';
COMMENT ON COLUMN credit_registration_subjects.external_credit_target_code_id IS 'The mooc.fi code, the same as credit_unit_id. NULL for a course module completion.';

CREATE VIEW credit_registration_eligible_completions AS
SELECT s.course_module_completion_id,
  s.user_id,
  s.course_id,
  s.course_module_id,
  s.completion_date,
  s.created_at,
  s.fully_eligible,
  s.subject_id,
  s.kind,
  s.credit_unit_id,
  s.external_completion_id,
  s.external_credit_target_id,
  s.external_credit_target_code_id
FROM credit_registration_subjects s
  LEFT JOIN course_modules cm ON cm.id = s.course_module_id
WHERE s.is_on_pipeline
  AND NOT s.is_withdrawn
  AND s.passed IS TRUE
  AND s.eligible_for_ects
  AND TRIM(s.uh_course_code) <> ''
  AND cm.deleted_at IS NULL
  AND (cm.credit_registration_route = 'platform') IS NOT FALSE;

COMMENT ON VIEW credit_registration_eligible_completions IS 'Completions the push path is responsible for: live, passed, ECTS-eligible, on a live unit with a course code (and, for a module, credit_registration_route platform), and on the pipeline. For a course module completion that is the push-path mark set at creation; the pull path excludes exactly the rows carrying it. Membership is the hard half of the predicate, which nothing recovers from by waiting; fully_eligible is the soft half, which a prerequisite completed or a suspected-cheating review dismissed can turn true later. Deliberately silent about whether a completion is paused or already has a ledger row: pausing freezes rows where they stand rather than making them ineligible, and having a row is credit_registration_registrable_completions.';
COMMENT ON COLUMN credit_registration_eligible_completions.fully_eligible IS 'False while the completion still waits on a prerequisite module or on a suspected-cheating review.';

CREATE VIEW credit_registration_registrable_completions AS
SELECT e.*
FROM credit_registration_eligible_completions e
WHERE NOT EXISTS (
    SELECT 1
    FROM credit_registrations cr
    WHERE cr.subject_id = e.subject_id
      AND cr.deleted_at IS NULL
  )
  AND NOT EXISTS (
    SELECT 1
    FROM course_module_completion_registered_to_study_registries r
    WHERE r.course_module_completion_id = e.course_module_completion_id
      AND r.deleted_at IS NULL
  )
  AND NOT EXISTS (
    SELECT 1
    FROM external_completions ec
    WHERE ec.id = e.external_completion_id
      AND ec.reported_at IS NOT NULL
  );

COMMENT ON VIEW credit_registration_registrable_completions IS 'Eligible completions that have no ledger row and are not already in the study registry through the pull path or reported to mooc.fi as registered under their code. Exactly the rows the materialiser creates a registration for, and so exactly the rows it may be accused of having missed. fully_eligible is not applied here: a completion still waiting on a prerequisite gets its row and waits in pending.';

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
