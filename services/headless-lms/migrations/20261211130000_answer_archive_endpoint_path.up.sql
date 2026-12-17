ALTER TABLE exercise_service_info
ADD COLUMN answer_archive_endpoint_path TEXT;
COMMENT ON COLUMN exercise_service_info.answer_archive_endpoint_path IS 'Where the service repacks an answer file for a download in another archive format or together with the exercise template. NULL when the service offers no such downloads.';
