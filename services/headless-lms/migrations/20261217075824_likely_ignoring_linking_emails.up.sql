ALTER TYPE credit_registration_state
ADD VALUE IF NOT EXISTS 'likely_ignoring_linking_emails'
AFTER 'pending';

ALTER TYPE credit_registration_admin_action
ADD VALUE IF NOT EXISTS 'mark_likely_ignoring_linking_emails';

ALTER TYPE email_template_type
ADD VALUE IF NOT EXISTS 'credit_registration_likely_ignoring_link_after_earlier_emails';
ALTER TYPE email_template_type
ADD VALUE IF NOT EXISTS 'credit_registration_likely_ignoring_link_first_contact';
ALTER TYPE email_template_type
ADD VALUE IF NOT EXISTS 'credit_registration_likely_ignoring_link_reminder';
ALTER TYPE email_template_type
ADD VALUE IF NOT EXISTS 'credit_registration_likely_ignoring_notice_after_earlier_emails';
ALTER TYPE email_template_type
ADD VALUE IF NOT EXISTS 'credit_registration_likely_ignoring_notice_first_contact';
ALTER TYPE email_template_type
ADD VALUE IF NOT EXISTS 'credit_registration_likely_ignoring_notice_reminder';

CREATE TYPE likely_ignoring_linking_mail_kind AS ENUM (
  'after_earlier_emails',
  'first_contact',
  'reminder'
);
COMMENT ON TYPE likely_ignoring_linking_mail_kind IS 'Which linking mail a registration in likely_ignoring_linking_emails got. after_earlier_emails and first_contact go out when a staff member moves the row into the state, by whether the person had linking mails for the course before; reminder goes out once, when that link expires unused.';

ALTER TABLE credit_registration_account_linking_emails
ADD COLUMN credit_registration_id UUID REFERENCES credit_registrations(id),
  ADD COLUMN likely_ignoring_kind likely_ignoring_linking_mail_kind,
  ADD COLUMN requested_by_user_id UUID REFERENCES users(id),
  ADD COLUMN other_sisu_address TEXT,
  ADD CONSTRAINT credit_registration_account_linking_emails_likely_ignoring CHECK (
    num_nonnulls(
      credit_registration_id,
      likely_ignoring_kind,
      requested_by_user_id
    ) IN (0, 3)
    AND (
      other_sisu_address IS NULL
      OR credit_registration_id IS NOT NULL
    )
  );
CREATE INDEX idx_account_linking_emails_credit_registration ON credit_registration_account_linking_emails (credit_registration_id)
WHERE credit_registration_id IS NOT NULL;
COMMENT ON COLUMN credit_registration_account_linking_emails.credit_registration_id IS 'The registration a staff member judged likely to be ignoring linking emails, for which this mail went out past the caps. NULL for every ordinary linking mail.';
COMMENT ON COLUMN credit_registration_account_linking_emails.likely_ignoring_kind IS 'Which template the link-emails phase sends this mail with. Set exactly when credit_registration_id is.';
COMMENT ON COLUMN credit_registration_account_linking_emails.requested_by_user_id IS 'The staff member whose judgment sent this mail past the caps. The reminder carries the first mail''s, since that judgment is what lets it past them too.';
COMMENT ON COLUMN credit_registration_account_linking_emails.other_sisu_address IS 'The person''s other Sisu address, which the reminder also writes to. NULL when Sisu holds no other, or it is the account''s own address.';
ALTER TABLE credit_registrations
ADD COLUMN likely_ignoring_linking_email_id UUID REFERENCES credit_registration_account_linking_emails(id);
COMMENT ON COLUMN credit_registrations.likely_ignoring_linking_email_id IS 'The likely-ignoring linking mail the registration follows in likely_ignoring_linking_emails: its own, or the live one another registration of the student''s got for the same Sisu person. The reminder replaces it on every registration following it. Not cleared when the row moves on, so read it only in that state.';

ALTER TYPE credit_registration_timeline_step
ADD VALUE IF NOT EXISTS 'likely_ignoring_linking_emails'
AFTER 'waiting_for_student_number';
