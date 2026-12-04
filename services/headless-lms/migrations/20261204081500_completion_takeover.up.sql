ALTER TABLE course_module_completions
ADD COLUMN taken_over_at TIMESTAMP WITH TIME ZONE;

COMMENT ON COLUMN course_module_completions.taken_over_at IS 'When this pipeline takes the completion over from the pull path, for a completion from before the push path (register_credits_via_suotar false). Set by hand. NULL or in the future changes nothing. Once it has passed, the study-registry pull leaves out the completion and its siblings on the module, marks from registrars are still accepted, and the student is shown the push path''s flow. From credit_registration_takeover_starts_at on, the push path registers it. register_credits_via_suotar stays false as a record of where the completion came from.';

ALTER TABLE external_completions
ADD COLUMN taken_over_at TIMESTAMP WITH TIME ZONE;

COMMENT ON COLUMN external_completions.taken_over_at IS 'mooc.fi''s taken_over_at of the completion, as last read. Once it has passed, a completion dated before the target''s cutoff is ours to register like a later one, from credit_registration_takeover_starts_at on, unless it is registered on mooc.fi first.';

CREATE FUNCTION credit_registration_takeover_starts_at(taken_over_at TIMESTAMP WITH TIME ZONE) RETURNS TIMESTAMP WITH TIME ZONE LANGUAGE sql IMMUTABLE AS $$
SELECT taken_over_at + INTERVAL '3 days' $$;

COMMENT ON FUNCTION credit_registration_takeover_starts_at(TIMESTAMP WITH TIME ZONE) IS 'When this pipeline starts registering a completion taken over at taken_over_at. The wait covers what a registrar sent to the study registry before the takeover and has not yet marked registered, which it cannot be asked about. Must match TAKEOVER_WAIT in models/src/library/credit_registration/takeover.rs.';

CREATE OR REPLACE VIEW credit_registration_subjects AS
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
  cmc.register_credits_via_suotar
  OR COALESCE(
    credit_registration_takeover_starts_at(cmc.taken_over_at) <= now(),
    FALSE
  ) AS is_on_pipeline,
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
  NULL::uuid AS external_credit_target_code_id,
  CASE
    WHEN NOT cmc.register_credits_via_suotar THEN credit_registration_takeover_starts_at(cmc.taken_over_at)
  END AS takeover_starts_at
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
        (
          ec.completion_date < t.delegated_at
          AND (
            (ec.taken_over_at <= now()) IS NOT TRUE
            -- Our own organization's registration of a completion we never sent was made by a
            -- registrar sharing our organization on mooc.fi.
            OR (
              ec.reported_at IS NOT NULL
              AND NOT EXISTS (
                SELECT 1
                FROM credit_registrations cr
                WHERE cr.external_completion_id = ec.id
                  AND cr.submitted_at IS NOT NULL
                  AND cr.deleted_at IS NULL
              )
            )
          )
        )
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
  COALESCE(
    ec.completion_date >= (
      SELECT t.delegated_at
      FROM external_credit_targets t
      WHERE t.id = ec.external_credit_target_id
    ),
    TRUE
  )
  OR COALESCE(
    credit_registration_takeover_starts_at(ec.taken_over_at) <= now(),
    FALSE
  ) AS is_on_pipeline,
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
  ec.external_credit_target_code_id,
  CASE
    WHEN ec.completion_date < (
      SELECT t.delegated_at
      FROM external_credit_targets t
      WHERE t.id = ec.external_credit_target_id
    ) THEN credit_registration_takeover_starts_at(ec.taken_over_at)
  END AS takeover_starts_at
FROM external_completions ec;

COMMENT ON COLUMN credit_registration_subjects.is_withdrawn IS 'The completion is no longer ours to register: deleted, or for mooc.fi also gone upstream, registered under the code by another organization or through a registered equivalent, dated before the cutoff and not taken over, registered on mooc.fi under our organization before we sent it, on a deleted target or code, or with a tier below the code''s minimum. Withdrawal cancels rows not yet submitted.';
COMMENT ON COLUMN credit_registration_subjects.is_on_pipeline IS 'Registered by this pipeline rather than the pull path: a course module completion carrying register_credits_via_suotar, a mooc.fi completion dated at or after the cutoff, or either kind taken over once takeover_starts_at has passed.';
COMMENT ON COLUMN credit_registration_subjects.takeover_starts_at IS 'For a completion the pull path owned until it was taken over, credit_registration_takeover_starts_at of its taken_over_at, which may still be ahead. NULL for every other completion. A ledger row whose subject has it set is one no student was asked to start, so it never gets the action-needed mail.';

CREATE OR REPLACE VIEW credit_registration_eligible_completions AS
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
  s.external_credit_target_code_id,
  s.takeover_starts_at
FROM credit_registration_subjects s
  LEFT JOIN course_modules cm ON cm.id = s.course_module_id
WHERE s.is_on_pipeline
  AND NOT s.is_withdrawn
  AND s.passed IS TRUE
  AND s.eligible_for_ects
  AND TRIM(s.uh_course_code) <> ''
  AND cm.deleted_at IS NULL
  AND (cm.credit_registration_route = 'platform') IS NOT FALSE;

COMMENT ON VIEW credit_registration_eligible_completions IS 'Completions the push path is responsible for: live, passed, ECTS-eligible, on a live unit with a course code (and, for a module, credit_registration_route platform), and on the pipeline. For a course module completion that is the push-path mark set at creation or a passed takeover; the pull path excludes both. Membership is the hard half of the predicate, which nothing recovers from by waiting; fully_eligible is the soft half, which a prerequisite completed or a suspected-cheating review dismissed can turn true later. Deliberately silent about whether a completion is paused or already has a ledger row: pausing freezes rows where they stand rather than making them ineligible, and having a row is credit_registration_registrable_completions.';
COMMENT ON COLUMN credit_registration_eligible_completions.takeover_starts_at IS 'See credit_registration_subjects.takeover_starts_at.';
