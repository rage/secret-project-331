ALTER TABLE course_module_suotar_configurations
ADD COLUMN completes_as_partial_attainment BOOLEAN NOT NULL DEFAULT FALSE;
COMMENT ON COLUMN course_module_suotar_configurations.completes_as_partial_attainment IS 'Set by an admin when Sisu is not expected to compose a course unit attainment from this module''s registrations, for example because the course unit''s method also needs other assessment items. Verify then accepts the assessment item attainment as the registration''s final result.';

ALTER TABLE external_credit_target_codes
ADD COLUMN completes_as_partial_attainment BOOLEAN NOT NULL DEFAULT FALSE;
COMMENT ON COLUMN external_credit_target_codes.completes_as_partial_attainment IS 'Set by an admin when Sisu is not expected to compose a course unit attainment from this code''s registrations, for example because the course unit''s method also needs other assessment items. Verify then accepts the assessment item attainment as the registration''s final result.';

ALTER TYPE sisu_catalog_check
ADD VALUE IF NOT EXISTS 'assessment_item_used_by_other_course_unit';
ALTER TYPE sisu_catalog_check
ADD VALUE IF NOT EXISTS 'method_needs_other_assessment_items';

ALTER TYPE credit_registration_admin_action
ADD VALUE IF NOT EXISTS 'set_course_module_partial_attainment';

ALTER TYPE email_template_type
ADD VALUE IF NOT EXISTS 'credit_registration_old_account_holder_address';
