-- The enum values the up migration added cannot be dropped, so they stay.
ALTER TABLE external_credit_target_codes DROP COLUMN completes_as_partial_attainment;
ALTER TABLE course_module_suotar_configurations DROP COLUMN completes_as_partial_attainment;
