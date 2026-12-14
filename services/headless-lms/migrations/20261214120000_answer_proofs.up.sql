ALTER TABLE exercise_service_info
ADD COLUMN submission_cost DOUBLE PRECISION NOT NULL DEFAULT 1;
COMMENT ON COLUMN exercise_service_info.submission_cost IS 'Roughly how expensive grading one submission is for the platform, as the service declares it: 1 is typical, well below 1 trivially cheap (a quiz checked in-process), about 4 runs code or tests in a container (tmc), up to 16 very heavy. Clamped to 0.1-16; 1 when the service declares nothing.';
ALTER TABLE exercise_service_info
ADD COLUMN prepares_answers BOOLEAN NOT NULL DEFAULT FALSE;
COMMENT ON COLUMN exercise_service_info.prepares_answers IS 'Whether the course material must ask the service''s iframe to prepare its answer right before submitting or pasting it. Only such an iframe may upload answer files, and only while it prepares.';
ALTER TABLE exercise_answer_uploads
ADD COLUMN awaiting_answer_proof_digest BYTEA,
  ADD COLUMN awaiting_answer_proof_expires_at TIMESTAMPTZ,
  ADD CONSTRAINT awaiting_answer_proof_has_expiry CHECK (
    (awaiting_answer_proof_digest IS NULL) = (awaiting_answer_proof_expires_at IS NULL)
  );
COMMENT ON COLUMN exercise_answer_uploads.awaiting_answer_proof_digest IS 'SHA-256 of the signature of the solved proof-of-work challenge the upload was made with, until a stored answer spends that challenge. A submit or snapshot may name the upload only while this is NULL or names the challenge it spends.';
COMMENT ON COLUMN exercise_answer_uploads.awaiting_answer_proof_expires_at IS 'When the challenge in awaiting_answer_proof_digest expires. An expired challenge can no longer be spent, so from then on the upload no longer waits for it.';
CREATE INDEX exercise_answer_uploads_awaiting_answer_proof_digest ON exercise_answer_uploads (awaiting_answer_proof_digest)
WHERE awaiting_answer_proof_digest IS NOT NULL;
