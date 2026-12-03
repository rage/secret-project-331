ALTER TABLE credit_registration_sisu_code_checks DROP CONSTRAINT credit_registration_sisu_code_checks_refusal_not_attained,
  DROP COLUMN refusal_code;

COMMENT ON COLUMN credit_registration_sisu_code_checks.checked_at IS 'When Sisu last answered about the code.';
