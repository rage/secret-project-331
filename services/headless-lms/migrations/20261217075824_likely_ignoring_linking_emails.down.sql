-- The enum values the up migration added cannot be dropped, so they stay.
UPDATE credit_registrations
SET state = 'pending'
WHERE state = 'likely_ignoring_linking_emails';
ALTER TABLE credit_registrations DROP COLUMN likely_ignoring_linking_email_id;
DROP INDEX idx_account_linking_emails_credit_registration;
ALTER TABLE credit_registration_account_linking_emails DROP CONSTRAINT credit_registration_account_linking_emails_likely_ignoring,
  DROP COLUMN other_sisu_address,
  DROP COLUMN requested_by_user_id,
  DROP COLUMN likely_ignoring_kind,
  DROP COLUMN credit_registration_id;
DROP TYPE likely_ignoring_linking_mail_kind;
