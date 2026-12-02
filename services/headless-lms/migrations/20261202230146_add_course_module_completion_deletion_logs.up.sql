CREATE TABLE course_module_completion_deletion_logs (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  course_module_completion_id UUID NOT NULL REFERENCES course_module_completions(id),
  user_id UUID NOT NULL REFERENCES users(id),
  deleted_by UUID NOT NULL REFERENCES users(id),
  course_id UUID NOT NULL REFERENCES courses(id),
  reason TEXT,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
  deleted_at TIMESTAMP WITH TIME ZONE
);

CREATE TRIGGER set_timestamp BEFORE
UPDATE ON course_module_completion_deletion_logs FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();

CREATE INDEX course_module_completion_deletion_logs_completion_idx ON course_module_completion_deletion_logs (course_module_completion_id);
CREATE INDEX course_module_completion_deletion_logs_user_idx ON course_module_completion_deletion_logs (user_id);

COMMENT ON TABLE course_module_completion_deletion_logs IS 'Records who deleted a course module completion, for example when a teacher resets a student''s exercises and chooses to delete their completion too.';
COMMENT ON COLUMN course_module_completion_deletion_logs.id IS 'A unique identifier for the log entry.';
COMMENT ON COLUMN course_module_completion_deletion_logs.course_module_completion_id IS 'The completion that was deleted.';
COMMENT ON COLUMN course_module_completion_deletion_logs.user_id IS 'The student whose completion was deleted.';
COMMENT ON COLUMN course_module_completion_deletion_logs.deleted_by IS 'The user who deleted the completion.';
COMMENT ON COLUMN course_module_completion_deletion_logs.course_id IS 'The course the completion belongs to.';
COMMENT ON COLUMN course_module_completion_deletion_logs.reason IS 'Why the completion was deleted.';
COMMENT ON COLUMN course_module_completion_deletion_logs.created_at IS 'Timestamp when the record was created, which is when the completion was deleted.';
COMMENT ON COLUMN course_module_completion_deletion_logs.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN course_module_completion_deletion_logs.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';
