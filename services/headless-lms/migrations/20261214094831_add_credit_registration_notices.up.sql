CREATE TYPE credit_registration_student_facing_status AS ENUM (
  'waiting_for_completion',
  'needs_student_number',
  'looking_for_enrolment',
  'needs_enrolment',
  'waiting_for_course_setup',
  'waiting_for_prerequisite',
  'sending',
  'waiting_for_sisu',
  'registered',
  'failed',
  'not_registering'
);
COMMENT ON TYPE credit_registration_student_facing_status IS 'The stage a student sees on a credit registration. Derived at read time from the ledger state and is never stored on a registration; mirrors StudentFacingCreditRegistrationStatus in headless-lms.';

CREATE TABLE credit_registration_notices (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  student_facing_statuses credit_registration_student_facing_status [] NOT NULL CHECK (cardinality(student_facing_statuses) > 0),
  course_id UUID REFERENCES courses(id),
  course_module_id UUID REFERENCES course_modules(id),
  starts_at TIMESTAMP WITH TIME ZONE,
  ends_at TIMESTAMP WITH TIME ZONE,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE,
  CHECK (num_nonnulls(course_id, course_module_id) <= 1),
  CHECK (ends_at > starts_at)
);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON credit_registration_notices FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE credit_registration_notices IS 'A notice shown to students on the credit registration page, for example during a Sisu outage. Added and removed by hand in the database. The text is in credit_registration_notice_translations.';
COMMENT ON COLUMN credit_registration_notices.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN credit_registration_notices.student_facing_statuses IS 'The notice is shown on registrations whose student-facing status is one of these.';
COMMENT ON COLUMN credit_registration_notices.course_id IS 'If set, the notice is shown only on registrations of this course. If both this and course_module_id are null, the notice applies to every course and to mooc.fi registrations.';
COMMENT ON COLUMN credit_registration_notices.course_module_id IS 'If set, the notice is shown only on registrations of this course module.';
COMMENT ON COLUMN credit_registration_notices.starts_at IS 'The notice is shown from this time on. If null, it is shown from its creation.';
COMMENT ON COLUMN credit_registration_notices.ends_at IS 'The notice is no longer shown from this time on. If null, it is shown until it is deleted.';
COMMENT ON COLUMN credit_registration_notices.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN credit_registration_notices.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN credit_registration_notices.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE credit_registration_notice_translations (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  credit_registration_notice_id UUID NOT NULL REFERENCES credit_registration_notices(id),
  language_code VARCHAR(15) NOT NULL CHECK (
    language_code ~ '^[a-z]{2,3}(-[A-Z][a-z]{3})?(-[A-Z]{2})?$'
  ),
  content TEXT NOT NULL CHECK (btrim(content) <> ''),
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE UNIQUE INDEX credit_registration_notice_translations_notice_language_uniqueness ON credit_registration_notice_translations (credit_registration_notice_id, language_code)
WHERE deleted_at IS NULL;
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON credit_registration_notice_translations FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE credit_registration_notice_translations IS 'The text of a credit registration notice in one language. Students whose UI language has no translation see the English one, or else any one.';
COMMENT ON COLUMN credit_registration_notice_translations.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN credit_registration_notice_translations.credit_registration_notice_id IS 'The notice this is the text of.';
COMMENT ON COLUMN credit_registration_notice_translations.language_code IS 'The language of the text, for example fi, en or sv.';
COMMENT ON COLUMN credit_registration_notice_translations.content IS 'The notice as plain text, shown as is. Line breaks are kept; HTML and Markdown are not rendered.';
COMMENT ON COLUMN credit_registration_notice_translations.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN credit_registration_notice_translations.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN credit_registration_notice_translations.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';
