ALTER TABLE credit_registration_sisu_code_checks
ADD COLUMN refusal_code credit_registration_error_code,
  ADD CONSTRAINT credit_registration_sisu_code_checks_refusal_not_attained CHECK (
    refusal_code IS NULL
    OR attained_at IS NULL
  );

COMMENT ON COLUMN credit_registration_sisu_code_checks.checked_at IS 'When Sisu last answered about the code, or refused to.';
COMMENT ON COLUMN credit_registration_sisu_code_checks.refusal_code IS 'Why the last lookup said nothing about the student''s attainments, such as course_code_not_found for a code Sisu does not know. A refused check is not an answer that the code is not held: rows whose equivalent it is fail for an operator to fix the configuration. NULL for an answer.';
