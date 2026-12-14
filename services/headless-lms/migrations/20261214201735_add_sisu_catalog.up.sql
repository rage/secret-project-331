CREATE TABLE sisu_tracked_realisations (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  course_code VARCHAR(255) NOT NULL CHECK (course_code = UPPER(TRIM(course_code))),
  realisation_id VARCHAR(255) NOT NULL CHECK (btrim(realisation_id) <> ''),
  first_seen_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  last_seen_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  last_listed_enrolment_count INT CHECK (last_listed_enrolment_count >= 0),
  last_listed_at TIMESTAMP WITH TIME ZONE,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE UNIQUE INDEX sisu_tracked_realisations_code_realisation ON sisu_tracked_realisations (course_code, realisation_id, deleted_at) NULLS NOT DISTINCT;
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON sisu_tracked_realisations FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE sisu_tracked_realisations IS 'A Sisu course unit realisation our students use on a course code, learned from resolved credit registrations and from the daily enrolment lists. Sisu cannot tell which realisation is the MOOC one, but these can, so the Sisu catalog checks and fetching are scoped to them. Aggregates only: no student is identifiable from a row.';
COMMENT ON COLUMN sisu_tracked_realisations.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN sisu_tracked_realisations.course_code IS 'The UH course code the realisation was seen on, trimmed and upper-cased like every credit registration code match.';
COMMENT ON COLUMN sisu_tracked_realisations.realisation_id IS 'The Sisu course unit realisation id.';
COMMENT ON COLUMN sisu_tracked_realisations.first_seen_at IS 'When an enrolment list or a credit registration first pointed at the realisation. A new row makes the code due for a Sisu catalog check at the next tick.';
COMMENT ON COLUMN sisu_tracked_realisations.last_seen_at IS 'When an enrolment list or a credit registration last pointed at the realisation.';
COMMENT ON COLUMN sisu_tracked_realisations.last_listed_enrolment_count IS 'How many people the latest enrolment list of the code listed on the realisation. Null when no list has shown it.';
COMMENT ON COLUMN sisu_tracked_realisations.last_listed_at IS 'When the enrolment list behind last_listed_enrolment_count arrived.';
COMMENT ON COLUMN sisu_tracked_realisations.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN sisu_tracked_realisations.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN sisu_tracked_realisations.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

INSERT INTO sisu_tracked_realisations (
    course_code,
    realisation_id,
    first_seen_at,
    last_seen_at
  )
SELECT UPPER(TRIM(uh_course_code)),
  selected_enrolment_realisation_id,
  MIN(created_at),
  MAX(updated_at)
FROM credit_registrations
WHERE selected_enrolment_realisation_id IS NOT NULL
  AND btrim(selected_enrolment_realisation_id) <> ''
  AND uh_course_code IS NOT NULL
  AND deleted_at IS NULL
GROUP BY 1,
  2;

CREATE TYPE sisu_catalog_check_outcome AS ENUM ('checked', 'not_in_sisu', 'could_not_check');
COMMENT ON TYPE sisu_catalog_check_outcome IS 'How the latest Sisu catalog check of a course code ended: checked (findings are current), not_in_sisu (no course unit has the code) or could_not_check (Sisu failed, a document did not parse, or the check needed more requests than a code is allowed).';

CREATE TABLE sisu_catalog_codes (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  course_code VARCHAR(255) NOT NULL CHECK (course_code = UPPER(TRIM(course_code))),
  course_unit_group_id VARCHAR(255),
  course_unit_group_count INT NOT NULL DEFAULT 0 CHECK (course_unit_group_count >= 0),
  group_resolved_at TIMESTAMP WITH TIME ZONE,
  course_unit_ids TEXT [] NOT NULL DEFAULT '{}',
  checked_at TIMESTAMP WITH TIME ZONE,
  last_outcome sisu_catalog_check_outcome,
  last_attempted_at TIMESTAMP WITH TIME ZONE,
  last_error TEXT,
  consecutive_failures INT NOT NULL DEFAULT 0 CHECK (consecutive_failures >= 0),
  retry_not_before TIMESTAMP WITH TIME ZONE,
  check_requested_at TIMESTAMP WITH TIME ZONE,
  documents_fetched_last_check INT NOT NULL DEFAULT 0 CHECK (documents_fetched_last_check >= 0),
  documents_reused_last_check INT NOT NULL DEFAULT 0 CHECK (documents_reused_last_check >= 0),
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE UNIQUE INDEX sisu_catalog_codes_course_code ON sisu_catalog_codes (course_code, deleted_at) NULLS NOT DISTINCT;
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON sisu_catalog_codes FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE sisu_catalog_codes IS 'One course code the sisu-catalog phase checks: how it maps to a Sisu course unit group, and when and how its latest check went. When a code is due is derived at read time, not stored.';
COMMENT ON COLUMN sisu_catalog_codes.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN sisu_catalog_codes.course_code IS 'The UH course code, trimmed and upper-cased.';
COMMENT ON COLUMN sisu_catalog_codes.course_unit_group_id IS 'The Sisu course unit group with exactly this code. Null when the code has not been looked up yet or Sisu has no course unit with it (then last_outcome is not_in_sisu).';
COMMENT ON COLUMN sisu_catalog_codes.course_unit_group_count IS 'How many course unit groups carry exactly this code. More than one is a finding; course_unit_group_id is then the first one Sisu lists.';
COMMENT ON COLUMN sisu_catalog_codes.group_resolved_at IS 'When the code was last looked up in Sisu''s course unit search. The lookup is repeated only when this is older than the stable refresh age.';
COMMENT ON COLUMN sisu_catalog_codes.course_unit_ids IS 'The ids of every version of the course unit group at the latest check.';
COMMENT ON COLUMN sisu_catalog_codes.checked_at IS 'When the latest check that ended checked or not_in_sisu finished. The findings describe Sisu as of this time.';
COMMENT ON COLUMN sisu_catalog_codes.last_outcome IS 'How the latest check ended. Null before the first one.';
COMMENT ON COLUMN sisu_catalog_codes.last_attempted_at IS 'When the latest check began, whatever its outcome.';
COMMENT ON COLUMN sisu_catalog_codes.last_error IS 'Why the latest check ended could_not_check. Null otherwise.';
COMMENT ON COLUMN sisu_catalog_codes.consecutive_failures IS 'Checks in a row that ended could_not_check. Spaces the next attempts out.';
COMMENT ON COLUMN sisu_catalog_codes.retry_not_before IS 'After a failed check, the code is not attempted again before this.';
COMMENT ON COLUMN sisu_catalog_codes.check_requested_at IS 'Set when a realisation is first seen on the code, making the code due at the next tick. Cleared by the next check that is not a failure.';
COMMENT ON COLUMN sisu_catalog_codes.documents_fetched_last_check IS 'Sisu documents the latest check fetched. With documents_reused_last_check, the store hit rate on the System tab.';
COMMENT ON COLUMN sisu_catalog_codes.documents_reused_last_check IS 'Sisu documents the latest check took from the store because they were fresh enough.';
COMMENT ON COLUMN sisu_catalog_codes.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN sisu_catalog_codes.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN sisu_catalog_codes.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TYPE sisu_document_kind AS ENUM (
  'course_unit',
  'assessment_item',
  'course_unit_realisation',
  'open_university_product',
  'person',
  'organisation'
);
COMMENT ON TYPE sisu_document_kind IS 'What a stored Sisu catalog document is. A course_unit is one version of a course unit.';

CREATE TABLE sisu_catalog_documents (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  kind sisu_document_kind NOT NULL,
  sisu_id VARCHAR(255) NOT NULL CHECK (btrim(sisu_id) <> ''),
  document JSONB,
  fetched_at TIMESTAMP WITH TIME ZONE NOT NULL,
  linked_ids TEXT [],
  linked_ids_fetched_at TIMESTAMP WITH TIME ZONE,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE,
  CHECK ((linked_ids IS NULL) = (linked_ids_fetched_at IS NULL))
);
CREATE UNIQUE INDEX sisu_catalog_documents_kind_sisu_id ON sisu_catalog_documents (kind, sisu_id, deleted_at) NULLS NOT DISTINCT;
CREATE INDEX sisu_catalog_documents_fetched_at ON sisu_catalog_documents (fetched_at);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON sisu_catalog_documents FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE sisu_catalog_documents IS 'Sisu catalog documents exactly as Sisu''s public Kori API returned them: the long-lived cache the Sisu catalog checks, course descriptions and chatbot contacts read. Kori is public: the documents, including person and organisation records, are the university''s public record and are stored unredacted.';
COMMENT ON COLUMN sisu_catalog_documents.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN sisu_catalog_documents.kind IS 'What the document is.';
COMMENT ON COLUMN sisu_catalog_documents.sisu_id IS 'The document''s id in Sisu.';
COMMENT ON COLUMN sisu_catalog_documents.document IS 'The document as fetched. Null when Sisu answered that it has no such document, which is itself evidence for the checks.';
COMMENT ON COLUMN sisu_catalog_documents.fetched_at IS 'When the document was fetched. Rows older than the retention period are deleted.';
COMMENT ON COLUMN sisu_catalog_documents.linked_ids IS 'For an assessment item, the ids of its realisations; for a course unit, the ids of its open university products. Null when that list has not been fetched, and for the other kinds.';
COMMENT ON COLUMN sisu_catalog_documents.linked_ids_fetched_at IS 'When linked_ids was fetched.';
COMMENT ON COLUMN sisu_catalog_documents.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN sisu_catalog_documents.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN sisu_catalog_documents.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TYPE sisu_endpoint AS ENUM (
  'course_unit_search',
  'course_units_by_group',
  'course_units_by_assessment_item',
  'course_unit',
  'assessment_items',
  'course_unit_realisations',
  'realisations_by_assessment_item',
  'open_university_products',
  'person',
  'organisation'
);
COMMENT ON TYPE sisu_endpoint IS 'A Sisu Kori API endpoint we call; mirrors KoriEndpoint in headless-lms.';
CREATE TYPE sisu_caller AS ENUM ('background', 'course_descriptions', 'chatbot');
COMMENT ON TYPE sisu_caller IS 'What made a Sisu Kori call: the sisu-catalog phase, or a read-through miss from the course description generator or the chatbot''s course contacts tool. Only background calls count toward the daily cap.';

CREATE TABLE sisu_api_calls (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  endpoint sisu_endpoint NOT NULL,
  caller sisu_caller NOT NULL,
  http_status INT,
  duration_ms INT NOT NULL CHECK (duration_ms >= 0),
  succeeded BOOLEAN NOT NULL,
  error_message TEXT,
  started_at TIMESTAMP WITH TIME ZONE NOT NULL,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE INDEX sisu_api_calls_caller_started ON sisu_api_calls (caller, started_at DESC);
CREATE INDEX sisu_api_calls_started ON sisu_api_calls (started_at DESC);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON sisu_api_calls FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE sisu_api_calls IS 'One call to Sisu''s public Kori API, written after it finishes. Kept apart from suotar_api_calls so Sisu failures never feed the Suotar outage alerts. Holds no bodies: the documents are in sisu_catalog_documents.';
COMMENT ON COLUMN sisu_api_calls.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN sisu_api_calls.endpoint IS 'Which Kori endpoint was called.';
COMMENT ON COLUMN sisu_api_calls.caller IS 'What made the call; background calls count toward the daily cap.';
COMMENT ON COLUMN sisu_api_calls.http_status IS 'The HTTP status Kori answered. Null when no answer arrived.';
COMMENT ON COLUMN sisu_api_calls.duration_ms IS 'How long the call took, in milliseconds.';
COMMENT ON COLUMN sisu_api_calls.succeeded IS 'Whether Kori answered with a usable response. A 404 for an unknown id counts as success.';
COMMENT ON COLUMN sisu_api_calls.error_message IS 'Why the call failed. Null when it succeeded.';
COMMENT ON COLUMN sisu_api_calls.started_at IS 'When the call was sent.';
COMMENT ON COLUMN sisu_api_calls.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN sisu_api_calls.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN sisu_api_calls.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TYPE sisu_catalog_check AS ENUM (
  'open_university_method_not_automatic',
  'degree_method_not_automatic',
  'no_responsible_teacher',
  'course_unit_not_active',
  'assessment_item_not_active',
  'no_live_realisation',
  'tracked_realisation_ended',
  'product_on_other_version',
  'module_grade_scale_mismatch',
  'method_credits_mismatch',
  'open_university_method_without_product',
  'product_excludes_live_realisation',
  'product_validity_ends_soon',
  'course_unit_not_approved',
  'borrowed_assessment_item',
  'grade_scale_differs',
  'study_field_count',
  'no_responsible_organisation',
  'assessment_item_in_several_versions',
  'live_versions_differ',
  'realisation_on_old_version',
  'several_course_unit_groups',
  'realisation_coverage_gap',
  'no_continuous_enrolment',
  'enrolment_ends_early',
  'realisation_without_teacher',
  'realisation_shared',
  'cooperation_network',
  'study_group_required',
  'unexpected_realisation',
  'module_credits_outside_assessment_item',
  'attainment_language_not_allowed'
);
COMMENT ON TYPE sisu_catalog_check IS 'One Sisu catalog check; mirrors SisuCatalogCheck in headless-lms, which holds each check''s tier, owner and wording.';

CREATE TABLE sisu_catalog_findings (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  course_code VARCHAR(255) NOT NULL CHECK (course_code = UPPER(TRIM(course_code))),
  check_id sisu_catalog_check NOT NULL,
  subject_id VARCHAR(255) NOT NULL,
  evidence JSONB NOT NULL,
  first_seen_at TIMESTAMP WITH TIME ZONE NOT NULL,
  last_seen_at TIMESTAMP WITH TIME ZONE NOT NULL,
  resolved_at TIMESTAMP WITH TIME ZONE,
  reported_at TIMESTAMP WITH TIME ZONE,
  reported_by_user_id UUID REFERENCES users(id),
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE,
  CHECK ((reported_at IS NULL) = (reported_by_user_id IS NULL)),
  CHECK (last_seen_at >= first_seen_at)
);
CREATE UNIQUE INDEX sisu_catalog_findings_open ON sisu_catalog_findings (course_code, check_id, subject_id)
WHERE resolved_at IS NULL
  AND deleted_at IS NULL;
CREATE INDEX sisu_catalog_findings_course_code ON sisu_catalog_findings (course_code);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON sisu_catalog_findings FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE sisu_catalog_findings IS 'A problem a Sisu catalog check found in a course code''s Sisu setup. A finding that goes away is resolved; if it comes back, a new row is opened, so the rows are the history.';
COMMENT ON COLUMN sisu_catalog_findings.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN sisu_catalog_findings.course_code IS 'The UH course code, trimmed and upper-cased.';
COMMENT ON COLUMN sisu_catalog_findings.check_id IS 'Which check found it.';
COMMENT ON COLUMN sisu_catalog_findings.subject_id IS 'What the finding is about: a Sisu course unit version, assessment item, realisation or product id, a course module or mooc.fi target code id, or the course code itself for code-wide findings.';
COMMENT ON COLUMN sisu_catalog_findings.evidence IS 'The facts behind the finding, as the latest check saw them; shaped per check.';
COMMENT ON COLUMN sisu_catalog_findings.first_seen_at IS 'When a check first found it.';
COMMENT ON COLUMN sisu_catalog_findings.last_seen_at IS 'When a check last found it.';
COMMENT ON COLUMN sisu_catalog_findings.resolved_at IS 'When a check first no longer found it. Null while it is open.';
COMMENT ON COLUMN sisu_catalog_findings.reported_at IS 'When an admin marked it reported to study services. A reported finding no longer counts toward the broken-configuration alert.';
COMMENT ON COLUMN sisu_catalog_findings.reported_by_user_id IS 'The admin who marked it reported.';
COMMENT ON COLUMN sisu_catalog_findings.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN sisu_catalog_findings.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN sisu_catalog_findings.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

ALTER TYPE credit_registration_admin_action_target
ADD VALUE IF NOT EXISTS 'sisu_catalog_finding';
ALTER TYPE credit_registration_admin_action
ADD VALUE IF NOT EXISTS 'mark_sisu_finding_reported';
ALTER TYPE credit_registration_admin_action
ADD VALUE IF NOT EXISTS 'clear_sisu_finding_reported';

INSERT INTO credit_registration_phase_state (phase, process_name, expected_interval_secs)
VALUES ('sisu-catalog', 'suotar-syncer', 600);
