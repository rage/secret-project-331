CREATE TABLE page_status_idempotency_keys (
  idempotency_key UUID NOT NULL PRIMARY KEY,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  user_id UUID REFERENCES users(id) NOT NULL,
  page_id UUID REFERENCES pages(id) NOT NULL
);

CREATE TRIGGER set_timestamp BEFORE
UPDATE ON page_status_idempotency_keys FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
CREATE INDEX page_status_idempotency_keys_created_at_idx ON page_status_idempotency_keys (created_at);

COMMENT ON TABLE page_status_idempotency_keys IS 'Page status idempotency keys identify successfully processed block viewing time batches. This prevents a batch from being processed multiple times.';
COMMENT ON COLUMN page_status_idempotency_keys.idempotency_key IS 'A unique, stable identifier for the batch.';
COMMENT ON COLUMN page_status_idempotency_keys.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN page_status_idempotency_keys.updated_at IS 'Timestamp when the record was last updated.';
COMMENT ON COLUMN page_status_idempotency_keys.user_id IS 'The user that is reading the page.';
COMMENT ON COLUMN page_status_idempotency_keys.page_id IS 'The page that the batch is being sent from.';
