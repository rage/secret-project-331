CREATE TYPE credit_registration_verdict_kind AS ENUM (
  'not_enrolled',
  'wrong_course',
  'handled_another_way'
);
COMMENT ON TYPE credit_registration_verdict_kind IS 'What an admin found when checking a student''s enrollment by hand. not_enrolled and wrong_course answer the student''s "I have enrolled" press; handled_another_way goes with canceling the registration.';

CREATE TABLE credit_registration_verdicts (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE,
  credit_registration_id UUID NOT NULL REFERENCES credit_registrations(id),
  kind credit_registration_verdict_kind NOT NULL,
  recorded_by_user_id UUID NOT NULL REFERENCES users(id),
  message TEXT CHECK (btrim(message) <> ''),
  wrong_course TEXT CHECK (btrim(wrong_course) <> ''),
  email_delivery_id UUID REFERENCES email_deliveries(id),
  cleared_at TIMESTAMP WITH TIME ZONE,
  withdrawn_at TIMESTAMP WITH TIME ZONE,
  withdrawn_by_user_id UUID REFERENCES users(id),
  CHECK ((kind = 'wrong_course') = (wrong_course IS NOT NULL)),
  CHECK (
    kind <> 'handled_another_way'
    OR (
      message IS NULL
      AND email_delivery_id IS NULL
      AND cleared_at IS NULL
      AND withdrawn_at IS NULL
    )
  ),
  CHECK ((withdrawn_at IS NULL) = (withdrawn_by_user_id IS NULL))
);
CREATE INDEX credit_registration_verdicts_registration ON credit_registration_verdicts (credit_registration_id)
WHERE deleted_at IS NULL;
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON credit_registration_verdicts FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE credit_registration_verdicts IS 'What an admin found when checking a registration''s enrollment in Sisu by hand. A not_enrolled or wrong_course verdict stands, showing the student a notice, until it is cleared, withdrawn or lapses; see credit_registration_standing_verdicts.';
COMMENT ON COLUMN credit_registration_verdicts.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN credit_registration_verdicts.created_at IS 'Timestamp when the record was created: when the admin recorded the verdict, which the student is told as the date of the check.';
COMMENT ON COLUMN credit_registration_verdicts.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN credit_registration_verdicts.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';
COMMENT ON COLUMN credit_registration_verdicts.credit_registration_id IS 'The registration, and so the course code, the verdict is about.';
COMMENT ON COLUMN credit_registration_verdicts.kind IS 'What the admin found.';
COMMENT ON COLUMN credit_registration_verdicts.recorded_by_user_id IS 'The admin who recorded the verdict.';
COMMENT ON COLUMN credit_registration_verdicts.message IS 'An optional message to the student, shown on their registration page and in the email exactly as written.';
COMMENT ON COLUMN credit_registration_verdicts.wrong_course IS 'On wrong_course only: the course the student enrolled on instead, as the admin wrote it. Shown to the student as written.';
COMMENT ON COLUMN credit_registration_verdicts.email_delivery_id IS 'The email that told the student, if the admin chose to send one.';
COMMENT ON COLUMN credit_registration_verdicts.cleared_at IS 'When the student pressed "Yes, I have enrolled" again, which ends the verdict.';
COMMENT ON COLUMN credit_registration_verdicts.withdrawn_at IS 'When an admin withdrew the verdict, which restores the student''s press without telling the student.';
COMMENT ON COLUMN credit_registration_verdicts.withdrawn_by_user_id IS 'The admin who withdrew the verdict.';

CREATE VIEW credit_registration_standing_verdicts AS
SELECT v.*
FROM credit_registration_verdicts v
  JOIN credit_registrations cr ON cr.id = v.credit_registration_id
WHERE v.kind IN ('not_enrolled', 'wrong_course')
  AND v.deleted_at IS NULL
  AND v.cleared_at IS NULL
  AND v.withdrawn_at IS NULL
  AND cr.deleted_at IS NULL
  AND cr.superseded_by_id IS NULL
  AND cr.selected_enrolment_id IS NULL
  AND NOT EXISTS (
    SELECT 1
    FROM verified_student_numbers vsn
    WHERE vsn.user_id = cr.user_id
      AND vsn.deleted_at IS NULL
      AND vsn.verified_at > v.created_at
  );
COMMENT ON VIEW credit_registration_standing_verdicts IS 'The not_enrolled and wrong_course verdicts in force: not cleared by a new press, not withdrawn, and not lapsed because an automatic check has found the enrollment since (the registration settled on an enrollment, or the student linked a student number, which only an enrollment-list listing leads to). While one stands, the student''s press does not count and the registration is off the Needs attention queue.';

CREATE TYPE credit_registration_same_person_confidence AS ENUM ('confirmed', 'staff_judgment');
COMMENT ON TYPE credit_registration_same_person_confidence IS 'How sure it is that two accounts belong to one person. confirmed: an email address in Sisu is the address of the account waiting for the student number. staff_judgment: an admin judged them to be the same person.';

CREATE TABLE credit_registration_old_account_cases (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE,
  credit_registration_id UUID NOT NULL REFERENCES credit_registrations(id),
  user_id UUID NOT NULL REFERENCES users(id),
  old_user_id UUID NOT NULL REFERENCES users(id),
  course_code VARCHAR(255) NOT NULL CHECK (btrim(course_code) <> ''),
  confidence credit_registration_same_person_confidence NOT NULL,
  sent_by_user_id UUID NOT NULL REFERENCES users(id),
  CHECK (user_id <> old_user_id)
);
CREATE INDEX credit_registration_old_account_cases_user ON credit_registration_old_account_cases (user_id)
WHERE deleted_at IS NULL;
CREATE INDEX credit_registration_old_account_cases_old_user ON credit_registration_old_account_cases (old_user_id)
WHERE deleted_at IS NULL;
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON credit_registration_old_account_cases FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE credit_registration_old_account_cases IS 'A student waiting for a student number that is linked to an older account of theirs, after an admin sent the instructions for moving it. Stands until the waiting account links a student number; never closed by hand.';
COMMENT ON COLUMN credit_registration_old_account_cases.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN credit_registration_old_account_cases.created_at IS 'Timestamp when the record was created: when the instructions were sent.';
COMMENT ON COLUMN credit_registration_old_account_cases.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN credit_registration_old_account_cases.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';
COMMENT ON COLUMN credit_registration_old_account_cases.credit_registration_id IS 'The waiting registration the admin looked into.';
COMMENT ON COLUMN credit_registration_old_account_cases.user_id IS 'The waiting account, which should get the student number.';
COMMENT ON COLUMN credit_registration_old_account_cases.old_user_id IS 'The older account the student number is linked to. Removing the number from it makes course_code''s enrollment list due at once, so the linking email follows within minutes.';
COMMENT ON COLUMN credit_registration_old_account_cases.course_code IS 'The course code of the waiting registration.';
COMMENT ON COLUMN credit_registration_old_account_cases.confidence IS 'How sure it was that the two accounts are one person, which decided what the emails revealed.';
COMMENT ON COLUMN credit_registration_old_account_cases.sent_by_user_id IS 'The admin who sent the instructions.';

ALTER TYPE email_template_type
ADD VALUE IF NOT EXISTS 'credit_registration_not_enrolled';
ALTER TYPE email_template_type
ADD VALUE IF NOT EXISTS 'credit_registration_wrong_course';
ALTER TYPE email_template_type
ADD VALUE IF NOT EXISTS 'credit_registration_old_account_sisu_address';
ALTER TYPE email_template_type
ADD VALUE IF NOT EXISTS 'credit_registration_old_account_confirmed';
ALTER TYPE email_template_type
ADD VALUE IF NOT EXISTS 'credit_registration_old_account_unconfirmed';

ALTER TYPE credit_registration_admin_action
ADD VALUE IF NOT EXISTS 'mark_not_enrolled';
ALTER TYPE credit_registration_admin_action
ADD VALUE IF NOT EXISTS 'mark_wrong_course';
ALTER TYPE credit_registration_admin_action
ADD VALUE IF NOT EXISTS 'withdraw_enrolment_verdict';
ALTER TYPE credit_registration_admin_action
ADD VALUE IF NOT EXISTS 'cancel_handled_another_way';
ALTER TYPE credit_registration_admin_action
ADD VALUE IF NOT EXISTS 'send_old_account_instructions';
