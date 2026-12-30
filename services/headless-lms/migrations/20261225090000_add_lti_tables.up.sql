-- The last statements lock exercises while the foreign keys already block writes to users and courses.
SET LOCAL lock_timeout = '5s';

CREATE TYPE lti_role AS ENUM (
  'tool',
  'platform'
);
COMMENT ON TYPE lti_role IS 'Which side of LTI this app is on: tool when another platform launches this app, platform when this app launches an external tool.';

CREATE TYPE lti_launch_outcome AS ENUM (
  'succeeded',
  'rejected'
);
COMMENT ON TYPE lti_launch_outcome IS 'How a launch attempt ended.';

CREATE TYPE lti_registration_state AS ENUM (
  'pending',
  'active',
  'inactive'
);
COMMENT ON TYPE lti_registration_state IS 'Whether a registration works. Only an active one can launch or be launched; a pending one waits for an admin or for the other system.';

CREATE TYPE lti_report_mode AS ENUM (
  'points',
  'completion',
  'grade'
);
COMMENT ON TYPE lti_report_mode IS 'What a course publication reports to the platform: points, whether the course module is completed, or the completion''s grade.';

CREATE TYPE lti_score_status AS ENUM (
  'waiting',
  'sent',
  'nothing',
  'failing',
  'given_up'
);
COMMENT ON TYPE lti_score_status IS 'Where a learner''s score for a platform is. Waiting: to be looked at, or held until it may leave. Sent: the platform has it. Nothing: there is no score, or it may not be sent. Failing: the last request failed and another follows. Given up: no other follows without a change.';

CREATE TYPE lti_score_change_kind AS ENUM (
  'changed',
  'reset',
  'resend'
);
COMMENT ON TYPE lti_score_change_kind IS 'What a note about a score asks for. Changed: the score may differ. Reset: as changed, and points that are gone here may be removed from the platform. Resend: as reset, and the score is sent even if the platform has it.';

CREATE TYPE lti_line_item_problem AS ENUM (
  'another_link',
  'no_owner',
  'no_scope',
  'another_site',
  'gone'
);
COMMENT ON TYPE lti_line_item_problem IS 'Why no score goes to the line item that a launch named. Another link: the platform says that it belongs to another link. No owner: the platform does not say whose it is. No scope: the platform does not let this app ask. Another site: it is not on the platform''s own site. Gone: the platform no longer has it.';

CREATE TYPE lti_platform_service AS ENUM (
  'token',
  'line_items',
  'scores'
);
COMMENT ON TYPE lti_platform_service IS 'The platform service a request went to.';

CREATE TYPE lti_tool_placement AS ENUM (
  'block',
  'exercise',
  'course_link'
);
COMMENT ON TYPE lti_tool_placement IS 'Where a tool link appears: in a page, as an exercise whose score counts, or as a link of the whole course.';

CREATE TABLE lti_platform_registrations (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  name TEXT NOT NULL CHECK (btrim(name) <> ''),
  state lti_registration_state NOT NULL,
  issuer TEXT,
  client_id TEXT,
  auth_login_url TEXT,
  auth_token_url TEXT,
  token_audience TEXT,
  jwks_url TEXT,
  public_key_pem TEXT,
  extra_origins TEXT [] NOT NULL DEFAULT '{}',
  registration_link_digest BYTEA,
  registration_link_expires_at TIMESTAMP WITH TIME ZONE,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE,
  CONSTRAINT lti_platform_registrations_endpoints_check CHECK (num_nonnulls(issuer, client_id, auth_login_url) IN (0, 3) AND (auth_token_url IS NULL OR issuer IS NOT NULL)),
  CONSTRAINT lti_platform_registrations_active_check CHECK (state <> 'active' OR (issuer IS NOT NULL AND num_nonnulls(jwks_url, public_key_pem) > 0)),
  CONSTRAINT lti_platform_registrations_link_check CHECK (num_nonnulls(registration_link_digest, registration_link_expires_at) IN (0, 2))
);
-- Not NULLS NOT DISTINCT like the others: several registrations may wait for their issuer.
CREATE UNIQUE INDEX lti_platform_registrations_issuer_client_id ON lti_platform_registrations (issuer, client_id) WHERE deleted_at IS NULL;
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_platform_registrations FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_platform_registrations IS 'A platform, such as a learning management system, that launches this app. Always looked up by issuer and client id together, because one issuer can serve many customers.';
COMMENT ON COLUMN lti_platform_registrations.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_platform_registrations.name IS 'The platform''s name, shown to learners and admins.';
COMMENT ON COLUMN lti_platform_registrations.state IS 'Only an active registration can launch.';
COMMENT ON COLUMN lti_platform_registrations.issuer IS 'The platform''s issuer, compared exactly. Null until the platform has answered a dynamic registration.';
COMMENT ON COLUMN lti_platform_registrations.client_id IS 'The client id the platform gave this app. Null like issuer.';
COMMENT ON COLUMN lti_platform_registrations.auth_login_url IS 'The platform''s OIDC authentication endpoint. Null like issuer.';
COMMENT ON COLUMN lti_platform_registrations.auth_token_url IS 'The platform''s access token endpoint. Null like issuer, and for a platform that takes no scores.';
COMMENT ON COLUMN lti_platform_registrations.token_audience IS 'The aud of client assertions, for platforms that want another value than auth_token_url.';
COMMENT ON COLUMN lti_platform_registrations.jwks_url IS 'Where the other system publishes its public keys.';
COMMENT ON COLUMN lti_platform_registrations.public_key_pem IS 'A pasted public key. Used instead of jwks_url when both are set.';
COMMENT ON COLUMN lti_platform_registrations.extra_origins IS 'Origins besides those of the platform''s addresses that also count as the platform: the access token, scores and learners may be sent there.';
COMMENT ON COLUMN lti_platform_registrations.registration_link_digest IS 'The SHA-256 digest of the token of the link that lets one platform fill in this draft. A new link replaces it, and an edit or the first use clears it.';
COMMENT ON COLUMN lti_platform_registrations.registration_link_expires_at IS 'When the registration link stops working. Set and cleared with registration_link_digest.';
COMMENT ON COLUMN lti_platform_registrations.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_platform_registrations.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_platform_registrations.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_platform_deployments (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  lti_platform_registration_id UUID NOT NULL REFERENCES lti_platform_registrations(id),
  deployment_id TEXT NOT NULL CHECK (deployment_id <> ''),
  name TEXT,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE UNIQUE INDEX lti_platform_deployments_registration_deployment ON lti_platform_deployments (lti_platform_registration_id, deployment_id, deleted_at) NULLS NOT DISTINCT;
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_platform_deployments FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_platform_deployments IS 'A deployment of this app inside a platform. A launch from an unknown deployment is refused.';
COMMENT ON COLUMN lti_platform_deployments.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_platform_deployments.lti_platform_registration_id IS 'The registration the deployment belongs to.';
COMMENT ON COLUMN lti_platform_deployments.deployment_id IS 'The platform''s own id for the deployment.';
COMMENT ON COLUMN lti_platform_deployments.name IS 'A label for admins.';
COMMENT ON COLUMN lti_platform_deployments.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_platform_deployments.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_platform_deployments.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_user_links (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  lti_platform_registration_id UUID NOT NULL REFERENCES lti_platform_registrations(id),
  sub TEXT NOT NULL CHECK (sub <> ''),
  user_id UUID NOT NULL REFERENCES users(id),
  last_used_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  unlinked_by UUID REFERENCES users(id),
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE UNIQUE INDEX lti_user_links_registration_sub ON lti_user_links (lti_platform_registration_id, sub, deleted_at) NULLS NOT DISTINCT;
CREATE UNIQUE INDEX lti_user_links_registration_user ON lti_user_links (lti_platform_registration_id, user_id, deleted_at) NULLS NOT DISTINCT;
CREATE INDEX lti_user_links_user_id ON lti_user_links (user_id);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_user_links FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_user_links IS 'Which account a platform''s user belongs to. Made only when the learner confirms it, never from a matching email. One to one within a registration.';
COMMENT ON COLUMN lti_user_links.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_user_links.lti_platform_registration_id IS 'The platform whose user is linked.';
COMMENT ON COLUMN lti_user_links.sub IS 'The platform''s id for the user.';
COMMENT ON COLUMN lti_user_links.user_id IS 'The account here.';
COMMENT ON COLUMN lti_user_links.last_used_at IS 'When the link was last used by a launch.';
COMMENT ON COLUMN lti_user_links.unlinked_by IS 'Who removed the link: the learner or an admin. Deleted rows are the history of who was linked.';
COMMENT ON COLUMN lti_user_links.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_user_links.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_user_links.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_platform_resource_links (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  lti_platform_deployment_id UUID NOT NULL REFERENCES lti_platform_deployments(id),
  resource_link_id TEXT NOT NULL CHECK (resource_link_id <> ''),
  target TEXT NOT NULL CHECK (target ~ '^(exam|course|chapter|page|exercise):[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$'),
  title TEXT,
  context_id TEXT,
  context_title TEXT,
  line_item_url TEXT CHECK (line_item_url <> ''),
  named_line_item_url TEXT CHECK (named_line_item_url <> ''),
  line_item_problem lti_line_item_problem,
  line_item_checked_at TIMESTAMP WITH TIME ZONE,
  line_items_url TEXT,
  ags_scopes TEXT [] NOT NULL DEFAULT '{}',
  scores_stopped_at TIMESTAMP WITH TIME ZONE,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE,
  CONSTRAINT lti_platform_resource_links_problem_check CHECK (
    line_item_problem IS NULL
    OR named_line_item_url IS NOT NULL
  )
);
CREATE UNIQUE INDEX lti_platform_resource_links_deployment_resource_link ON lti_platform_resource_links (lti_platform_deployment_id, resource_link_id, deleted_at) NULLS NOT DISTINCT;
CREATE INDEX lti_platform_resource_links_target ON lti_platform_resource_links (target) WHERE deleted_at IS NULL;
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_platform_resource_links FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_platform_resource_links IS 'A link inside a platform that opens something here. Filled in from launches: the latest one wins.';
COMMENT ON COLUMN lti_platform_resource_links.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_platform_resource_links.lti_platform_deployment_id IS 'The deployment the link is in.';
COMMENT ON COLUMN lti_platform_resource_links.resource_link_id IS 'The platform''s own id for the link.';
COMMENT ON COLUMN lti_platform_resource_links.target IS 'What the link opens now, as <kind>:<uuid>. Mirrors LtiTarget in headless-lms.';
COMMENT ON COLUMN lti_platform_resource_links.title IS 'The link''s title in the platform.';
COMMENT ON COLUMN lti_platform_resource_links.context_id IS 'The platform''s id for the course the link is in.';
COMMENT ON COLUMN lti_platform_resource_links.context_title IS 'The name of the course the link is in.';
COMMENT ON COLUMN lti_platform_resource_links.line_item_url IS 'Where scores for the link go. Set only after the platform has said that the line item belongs to the link.';
COMMENT ON COLUMN lti_platform_resource_links.named_line_item_url IS 'Another line item that a launch has named. Null if none has, or once it has been checked. The same as line_item_url while the platform does not find that one.';
COMMENT ON COLUMN lti_platform_resource_links.line_item_problem IS 'Why named_line_item_url gets no scores. Null while it is unchecked.';
COMMENT ON COLUMN lti_platform_resource_links.line_item_checked_at IS 'When the platform was last asked about named_line_item_url. Null if it has not been asked.';
COMMENT ON COLUMN lti_platform_resource_links.line_items_url IS 'The platform''s line item container for the course. Null when the platform sent none.';
COMMENT ON COLUMN lti_platform_resource_links.ags_scopes IS 'The grade service scopes the platform offered.';
COMMENT ON COLUMN lti_platform_resource_links.scores_stopped_at IS 'When staff stopped the link''s scores. What the platform has stays there. Null while scores are sent.';
COMMENT ON COLUMN lti_platform_resource_links.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_platform_resource_links.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_platform_resource_links.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_platform_link_users (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  lti_platform_resource_link_id UUID NOT NULL REFERENCES lti_platform_resource_links(id),
  user_id UUID NOT NULL REFERENCES users(id),
  target TEXT NOT NULL CHECK (target ~ '^(exam|course|chapter|page|exercise):[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$'),
  is_learner BOOLEAN NOT NULL DEFAULT TRUE,
  last_launched_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE UNIQUE INDEX lti_platform_link_users_link_user_target ON lti_platform_link_users (lti_platform_resource_link_id, user_id, target, deleted_at) NULLS NOT DISTINCT;
CREATE INDEX lti_platform_link_users_user_target ON lti_platform_link_users (user_id, target);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_platform_link_users FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_platform_link_users IS 'What each user has opened through which link. Makes the user eligible for a launched exam, and says whose scores to send where.';
COMMENT ON COLUMN lti_platform_link_users.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_platform_link_users.lti_platform_resource_link_id IS 'The link the user launched.';
COMMENT ON COLUMN lti_platform_link_users.user_id IS 'The linked account.';
COMMENT ON COLUMN lti_platform_link_users.target IS 'What the launch opened. Kept here because the link may be pointed elsewhere later, which must not carry the user along.';
COMMENT ON COLUMN lti_platform_link_users.is_learner IS 'Whether the last launch had a learner role, or no role that says otherwise. Platforms refuse scores of others.';
COMMENT ON COLUMN lti_platform_link_users.last_launched_at IS 'When the user last opened this target through the link.';
COMMENT ON COLUMN lti_platform_link_users.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_platform_link_users.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_platform_link_users.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_exam_publications (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  exam_id UUID NOT NULL REFERENCES exams(id),
  lti_platform_registration_id UUID NOT NULL REFERENCES lti_platform_registrations(id),
  grade_sync BOOLEAN NOT NULL,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE UNIQUE INDEX lti_exam_publications_exam_registration ON lti_exam_publications (exam_id, lti_platform_registration_id, deleted_at) NULLS NOT DISTINCT;
CREATE INDEX lti_exam_publications_registration_id ON lti_exam_publications (lti_platform_registration_id);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_exam_publications FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_exam_publications IS 'An exam that a platform may open. A launch into an exam without one is refused.';
COMMENT ON COLUMN lti_exam_publications.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_exam_publications.exam_id IS 'The published exam.';
COMMENT ON COLUMN lti_exam_publications.lti_platform_registration_id IS 'The platform that may open it.';
COMMENT ON COLUMN lti_exam_publications.grade_sync IS 'Whether scores are sent to the platform once the exam''s results may be seen.';
COMMENT ON COLUMN lti_exam_publications.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_exam_publications.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_exam_publications.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_course_publications (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  course_language_group_id UUID NOT NULL REFERENCES course_language_groups(id),
  lti_platform_registration_id UUID NOT NULL REFERENCES lti_platform_registrations(id),
  grade_sync BOOLEAN NOT NULL,
  report_mode lti_report_mode NOT NULL DEFAULT 'points',
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE UNIQUE INDEX lti_course_publications_course_registration ON lti_course_publications (course_language_group_id, lti_platform_registration_id, deleted_at) NULLS NOT DISTINCT;
CREATE INDEX lti_course_publications_registration_id ON lti_course_publications (lti_platform_registration_id);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_course_publications FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_course_publications IS 'A course that a platform may open, with everything in it and in every language version.';
COMMENT ON COLUMN lti_course_publications.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_course_publications.course_language_group_id IS 'The published course, as the group of its language versions.';
COMMENT ON COLUMN lti_course_publications.lti_platform_registration_id IS 'The platform that may open it.';
COMMENT ON COLUMN lti_course_publications.grade_sync IS 'Whether scores are sent to the platform.';
COMMENT ON COLUMN lti_course_publications.report_mode IS 'What a link to the whole course reports.';
COMMENT ON COLUMN lti_course_publications.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_course_publications.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_course_publications.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_scores (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  lti_platform_resource_link_id UUID NOT NULL REFERENCES lti_platform_resource_links(id),
  user_id UUID NOT NULL REFERENCES users(id),
  status lti_score_status NOT NULL DEFAULT 'waiting',
  due_at TIMESTAMP WITH TIME ZONE DEFAULT now(),
  is_changed BOOLEAN NOT NULL DEFAULT TRUE,
  may_clear BOOLEAN NOT NULL DEFAULT FALSE,
  sent_digest TEXT,
  sent_at TIMESTAMP WITH TIME ZONE,
  may_have_points BOOLEAN NOT NULL DEFAULT FALSE,
  failure_count INT NOT NULL DEFAULT 0 CHECK (failure_count >= 0),
  failing_since TIMESTAMP WITH TIME ZONE,
  last_error TEXT CHECK (last_error <> ''),
  last_http_status INT,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  CONSTRAINT lti_scores_due_check CHECK ((status = 'given_up') = (due_at IS NULL))
);
CREATE UNIQUE INDEX lti_scores_link_user ON lti_scores (lti_platform_resource_link_id, user_id);
CREATE INDEX lti_scores_due ON lti_scores (due_at) WHERE due_at IS NOT NULL;
CREATE INDEX lti_scores_user_id ON lti_scores (user_id);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_scores FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_scores IS 'What a platform has of each learner''s score under each link, and when to compare it with the score here again. Never holds a score: it is computed when the row is looked at. Only the syncer writes it, one platform at a time. There is no deleted_at: the platform keeps what it has when a link is deleted, and rows of deleted accounts are removed for good.';
COMMENT ON COLUMN lti_scores.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_scores.lti_platform_resource_link_id IS 'The link whose score is sent.';
COMMENT ON COLUMN lti_scores.user_id IS 'Whose score is sent.';
COMMENT ON COLUMN lti_scores.status IS 'Where the score is.';
COMMENT ON COLUMN lti_scores.due_at IS 'When to look at the score again. Null only for one that was given up.';
COMMENT ON COLUMN lti_scores.is_changed IS 'Whether something happened since the last look. Such rows go before the daily looks.';
COMMENT ON COLUMN lti_scores.may_clear IS 'Whether points that are gone here may be removed from the platform: something has happened that removes them.';
COMMENT ON COLUMN lti_scores.sent_digest IS 'A digest of the last accepted score, its line item and the platform''s id for the learner. Null if nothing was accepted, or while the platform may have something else.';
COMMENT ON COLUMN lti_scores.sent_at IS 'The timestamp of the last accepted score. The next one must be later.';
COMMENT ON COLUMN lti_scores.may_have_points IS 'Whether the platform may have points of the learner from this app.';
COMMENT ON COLUMN lti_scores.failure_count IS 'Failed requests in a row.';
COMMENT ON COLUMN lti_scores.failing_since IS 'The first of the failures in a row that were not about the whole platform. The score is given up a fixed time after it.';
COMMENT ON COLUMN lti_scores.last_error IS 'Why the last request failed, for staff. Never holds a score or personal data. Null if it did not.';
COMMENT ON COLUMN lti_scores.last_http_status IS 'What the platform answered when the last request failed. Null if it did not answer or the request did not fail.';
COMMENT ON COLUMN lti_scores.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_scores.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';

CREATE TABLE lti_score_changes (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  lti_platform_resource_link_id UUID NOT NULL REFERENCES lti_platform_resource_links(id),
  user_id UUID REFERENCES users(id),
  kind lti_score_change_kind NOT NULL
);
CREATE INDEX lti_score_changes_link_id ON lti_score_changes (lti_platform_resource_link_id);
CREATE INDEX lti_score_changes_user_id ON lti_score_changes (user_id);
COMMENT ON TABLE lti_score_changes IS 'Notes that scores must be looked at. Adding one never waits for another transaction. The syncer brings them to lti_scores and removes them for good, so an old row means that it is not running. There is no updated_at or deleted_at, because a note never changes.';
COMMENT ON COLUMN lti_score_changes.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_score_changes.created_at IS 'Timestamp when the note was made.';
COMMENT ON COLUMN lti_score_changes.lti_platform_resource_link_id IS 'The link whose scores may differ.';
COMMENT ON COLUMN lti_score_changes.user_id IS 'Whose score may differ. Null for everyone who has opened the link.';
COMMENT ON COLUMN lti_score_changes.kind IS 'What the note asks for.';

CREATE TABLE lti_delivery_pauses (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  lti_platform_registration_id UUID NOT NULL REFERENCES lti_platform_registrations(id),
  lti_platform_resource_link_id UUID REFERENCES lti_platform_resource_links(id),
  failure_count INT NOT NULL DEFAULT 0 CHECK (failure_count >= 0),
  failing_since TIMESTAMP WITH TIME ZONE,
  paused_until TIMESTAMP WITH TIME ZONE,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX lti_delivery_pauses_platform_link ON lti_delivery_pauses (lti_platform_registration_id, lti_platform_resource_link_id) NULLS NOT DISTINCT;
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_delivery_pauses FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_delivery_pauses IS 'Platforms, and links on them, that keep failing or have asked to wait. No scores are sent there for a while. The row is removed for good once a score is accepted, so there is no deleted_at.';
COMMENT ON COLUMN lti_delivery_pauses.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_delivery_pauses.lti_platform_registration_id IS 'The platform.';
COMMENT ON COLUMN lti_delivery_pauses.lti_platform_resource_link_id IS 'The link that alone is failing. Null if the whole platform is.';
COMMENT ON COLUMN lti_delivery_pauses.failure_count IS 'Failed requests in a row.';
COMMENT ON COLUMN lti_delivery_pauses.failing_since IS 'The first of the failures in a row. Null if the platform has only asked to wait.';
COMMENT ON COLUMN lti_delivery_pauses.paused_until IS 'No scores are sent before this. A time in the past means that the next score tries whether it works again.';
COMMENT ON COLUMN lti_delivery_pauses.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_delivery_pauses.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';

CREATE TABLE lti_service_calls (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  lti_platform_registration_id UUID NOT NULL REFERENCES lti_platform_registrations(id),
  lti_score_id UUID REFERENCES lti_scores(id) ON DELETE SET NULL,
  service lti_platform_service NOT NULL,
  http_method VARCHAR(16) NOT NULL,
  url TEXT NOT NULL,
  http_status INT,
  duration_ms INT NOT NULL CHECK (duration_ms >= 0),
  succeeded BOOLEAN NOT NULL,
  error_message TEXT,
  started_at TIMESTAMP WITH TIME ZONE NOT NULL,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE INDEX lti_service_calls_registration_started ON lti_service_calls (lti_platform_registration_id, started_at DESC);
CREATE INDEX lti_service_calls_score_id ON lti_service_calls (lti_score_id);
CREATE INDEX lti_service_calls_started ON lti_service_calls (started_at DESC);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_service_calls FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_service_calls IS 'One request to a platform''s service, for diagnostics. Holds no bodies, because they name users and their scores.';
COMMENT ON COLUMN lti_service_calls.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_service_calls.lti_platform_registration_id IS 'The platform that was called.';
COMMENT ON COLUMN lti_service_calls.lti_score_id IS 'The score the request was for, if any.';
COMMENT ON COLUMN lti_service_calls.service IS 'Which service was called.';
COMMENT ON COLUMN lti_service_calls.http_method IS 'The request''s method.';
COMMENT ON COLUMN lti_service_calls.url IS 'The request''s URL.';
COMMENT ON COLUMN lti_service_calls.http_status IS 'The status the platform answered. Null when no answer arrived.';
COMMENT ON COLUMN lti_service_calls.duration_ms IS 'How long the request took, in milliseconds.';
COMMENT ON COLUMN lti_service_calls.succeeded IS 'Whether the platform did what was asked.';
COMMENT ON COLUMN lti_service_calls.error_message IS 'Why the request failed. Never holds a score or personal data.';
COMMENT ON COLUMN lti_service_calls.started_at IS 'When the request was sent.';
COMMENT ON COLUMN lti_service_calls.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_service_calls.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_service_calls.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_tool_registrations (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  name TEXT NOT NULL CHECK (btrim(name) <> ''),
  state lti_registration_state NOT NULL,
  client_id TEXT NOT NULL CHECK (client_id <> ''),
  login_url TEXT NOT NULL,
  target_link_uri TEXT NOT NULL,
  deep_linking_url TEXT,
  redirect_uris TEXT [] NOT NULL CHECK (cardinality(redirect_uris) > 0),
  jwks_url TEXT,
  public_key_pem TEXT,
  allowed_scopes TEXT [] NOT NULL DEFAULT '{}',
  share_name BOOLEAN NOT NULL DEFAULT FALSE,
  share_email BOOLEAN NOT NULL DEFAULT FALSE,
  allow_media_capture BOOLEAN NOT NULL DEFAULT FALSE,
  custom_parameters JSONB NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(custom_parameters) = 'object'),
  operator_name TEXT,
  privacy_policy_url TEXT,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE UNIQUE INDEX lti_tool_registrations_client_id ON lti_tool_registrations (client_id);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_tool_registrations FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_tool_registrations IS 'An external tool that this app launches.';
COMMENT ON COLUMN lti_tool_registrations.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_tool_registrations.name IS 'The tool''s name, shown to teachers and learners.';
COMMENT ON COLUMN lti_tool_registrations.state IS 'Only an active tool can be launched or call back.';
COMMENT ON COLUMN lti_tool_registrations.client_id IS 'The client id this app gave the tool. Never reused.';
COMMENT ON COLUMN lti_tool_registrations.login_url IS 'The tool''s OIDC login initiation endpoint.';
COMMENT ON COLUMN lti_tool_registrations.target_link_uri IS 'What a launch opens when the link has no address of its own.';
COMMENT ON COLUMN lti_tool_registrations.deep_linking_url IS 'Where the tool''s content picker opens. Null when the tool has none.';
COMMENT ON COLUMN lti_tool_registrations.redirect_uris IS 'The only addresses an id_token may be sent to, compared exactly.';
COMMENT ON COLUMN lti_tool_registrations.jwks_url IS 'Where the other system publishes its public keys.';
COMMENT ON COLUMN lti_tool_registrations.public_key_pem IS 'A pasted public key. Used instead of jwks_url when both are set.';
COMMENT ON COLUMN lti_tool_registrations.allowed_scopes IS 'The service scopes the tool may be granted.';
COMMENT ON COLUMN lti_tool_registrations.share_name IS 'Whether the tool receives users'' names.';
COMMENT ON COLUMN lti_tool_registrations.share_email IS 'Whether the tool receives users'' emails.';
COMMENT ON COLUMN lti_tool_registrations.allow_media_capture IS 'Whether the tool''s frame may ask the user for the microphone, the camera and the screen.';
COMMENT ON COLUMN lti_tool_registrations.custom_parameters IS 'Custom parameters sent with every launch, as an object of strings.';
COMMENT ON COLUMN lti_tool_registrations.operator_name IS 'Who runs the tool, shown to learners.';
COMMENT ON COLUMN lti_tool_registrations.privacy_policy_url IS 'The operator''s privacy policy, shown to learners.';
COMMENT ON COLUMN lti_tool_registrations.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_tool_registrations.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_tool_registrations.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_tool_deployments (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  lti_tool_registration_id UUID NOT NULL REFERENCES lti_tool_registrations(id),
  organization_id UUID REFERENCES organizations(id),
  course_id UUID REFERENCES courses(id),
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE,
  CHECK (num_nonnulls(organization_id, course_id) <= 1)
);
CREATE UNIQUE INDEX lti_tool_deployments_tool_place ON lti_tool_deployments (lti_tool_registration_id, organization_id, course_id, deleted_at) NULLS NOT DISTINCT;
CREATE INDEX lti_tool_deployments_organization_id ON lti_tool_deployments (organization_id);
CREATE INDEX lti_tool_deployments_course_id ON lti_tool_deployments (course_id);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_tool_deployments FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_tool_deployments IS 'Where a tool is available: in one course, in an organization or, with neither set, everywhere. The deployment id that the tool sees is the id of its registration.';
COMMENT ON COLUMN lti_tool_deployments.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_tool_deployments.lti_tool_registration_id IS 'The deployed tool.';
COMMENT ON COLUMN lti_tool_deployments.organization_id IS 'The organization the tool is available in.';
COMMENT ON COLUMN lti_tool_deployments.course_id IS 'The course the tool is available in.';
COMMENT ON COLUMN lti_tool_deployments.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_tool_deployments.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_tool_deployments.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_tool_user_ids (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  lti_tool_registration_id UUID NOT NULL REFERENCES lti_tool_registrations(id),
  user_id UUID NOT NULL REFERENCES users(id),
  sub TEXT NOT NULL DEFAULT uuid_generate_v4()::TEXT CHECK (sub <> ''),
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE UNIQUE INDEX lti_tool_user_ids_tool_user ON lti_tool_user_ids (lti_tool_registration_id, user_id, deleted_at) NULLS NOT DISTINCT;
CREATE UNIQUE INDEX lti_tool_user_ids_tool_sub ON lti_tool_user_ids (lti_tool_registration_id, sub, deleted_at) NULLS NOT DISTINCT;
CREATE INDEX lti_tool_user_ids_user_id ON lti_tool_user_ids (user_id);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_tool_user_ids FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_tool_user_ids IS 'The pseudonymous id each tool knows a user by, so that tools cannot compare users with each other.';
COMMENT ON COLUMN lti_tool_user_ids.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_tool_user_ids.lti_tool_registration_id IS 'The tool that knows the user by this id.';
COMMENT ON COLUMN lti_tool_user_ids.user_id IS 'The user.';
COMMENT ON COLUMN lti_tool_user_ids.sub IS 'The id sent to the tool. Random, so it says nothing about the user.';
COMMENT ON COLUMN lti_tool_user_ids.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_tool_user_ids.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_tool_user_ids.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_tool_resource_links (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  lti_tool_registration_id UUID NOT NULL REFERENCES lti_tool_registrations(id),
  course_id UUID NOT NULL REFERENCES courses(id),
  placement lti_tool_placement NOT NULL,
  exercise_id UUID REFERENCES exercises(id),
  title TEXT NOT NULL,
  description TEXT,
  target_link_uri TEXT,
  custom_parameters JSONB NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(custom_parameters) = 'object'),
  opens_in_new_window BOOLEAN NOT NULL DEFAULT FALSE,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE,
  CHECK (exercise_id IS NULL OR placement = 'exercise')
);
CREATE UNIQUE INDEX lti_tool_resource_links_exercise ON lti_tool_resource_links (exercise_id) WHERE deleted_at IS NULL;
CREATE INDEX lti_tool_resource_links_course_id ON lti_tool_resource_links (course_id);
CREATE INDEX lti_tool_resource_links_registration_id ON lti_tool_resource_links (lti_tool_registration_id);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_tool_resource_links FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_tool_resource_links IS 'A placement of a tool in a course. The row''s id is the resource link id the tool sees.';
COMMENT ON COLUMN lti_tool_resource_links.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_tool_resource_links.lti_tool_registration_id IS 'The tool.';
COMMENT ON COLUMN lti_tool_resource_links.course_id IS 'The course the link is in, also the LTI context.';
COMMENT ON COLUMN lti_tool_resource_links.placement IS 'Where in the course the link appears.';
COMMENT ON COLUMN lti_tool_resource_links.exercise_id IS 'The exercise that the tool''s score counts for. Null for other placements, and until the exercise has been saved.';
COMMENT ON COLUMN lti_tool_resource_links.title IS 'The link''s title, also sent to the tool.';
COMMENT ON COLUMN lti_tool_resource_links.description IS 'The link''s description, as plain text.';
COMMENT ON COLUMN lti_tool_resource_links.target_link_uri IS 'What the link opens in the tool. Null opens the tool''s own target_link_uri.';
COMMENT ON COLUMN lti_tool_resource_links.custom_parameters IS 'Custom parameters of this link, as an object of strings. The tool''s win over them.';
COMMENT ON COLUMN lti_tool_resource_links.opens_in_new_window IS 'Whether the tool opens in a new window instead of inside the page.';
COMMENT ON COLUMN lti_tool_resource_links.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_tool_resource_links.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_tool_resource_links.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_tool_resource_link_users (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  lti_tool_resource_link_id UUID NOT NULL REFERENCES lti_tool_resource_links(id),
  user_id UUID NOT NULL REFERENCES users(id),
  last_launched_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  last_score_at TIMESTAMP WITH TIME ZONE,
  submitted_at TIMESTAMP WITH TIME ZONE,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE UNIQUE INDEX lti_tool_resource_link_users_link_user ON lti_tool_resource_link_users (lti_tool_resource_link_id, user_id, deleted_at) NULLS NOT DISTINCT;
CREATE INDEX lti_tool_resource_link_users_user_id ON lti_tool_resource_link_users (user_id);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_tool_resource_link_users FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_tool_resource_link_users IS 'Which users have launched which placement of a tool. The tool may send scores only for them, so rows are kept when the launch log is purged.';
COMMENT ON COLUMN lti_tool_resource_link_users.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_tool_resource_link_users.lti_tool_resource_link_id IS 'The placement the user launched.';
COMMENT ON COLUMN lti_tool_resource_link_users.user_id IS 'The user who launched it.';
COMMENT ON COLUMN lti_tool_resource_link_users.last_launched_at IS 'When the user last launched the placement.';
COMMENT ON COLUMN lti_tool_resource_link_users.last_score_at IS 'The time that the tool gave the last final score it sent for the user. Scores that are not newer are ignored. Null when none has come.';
COMMENT ON COLUMN lti_tool_resource_link_users.submitted_at IS 'When the user handed in their work, from the first message that said so before its final score. A final score that comes after the deadline counts if this is before it.';
COMMENT ON COLUMN lti_tool_resource_link_users.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_tool_resource_link_users.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_tool_resource_link_users.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_tool_score_log_entries (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  lti_tool_resource_link_id UUID NOT NULL REFERENCES lti_tool_resource_links(id),
  user_id UUID REFERENCES users(id),
  outcome TEXT NOT NULL CHECK (outcome <> ''),
  tool_timestamp TIMESTAMP WITH TIME ZONE NOT NULL,
  score_given DOUBLE PRECISION,
  score_maximum DOUBLE PRECISION,
  times_received INTEGER NOT NULL DEFAULT 1 CHECK (times_received > 0),
  first_received_at TIMESTAMP WITH TIME ZONE NOT NULL,
  last_received_at TIMESTAMP WITH TIME ZONE NOT NULL,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE UNIQUE INDEX lti_tool_score_log_entries_link_user_outcome ON lti_tool_score_log_entries (lti_tool_resource_link_id, user_id, outcome, deleted_at) NULLS NOT DISTINCT;
CREATE INDEX lti_tool_score_log_entries_user_id ON lti_tool_score_log_entries (user_id);
CREATE INDEX lti_tool_score_log_entries_last_received_at ON lti_tool_score_log_entries (last_received_at);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_tool_score_log_entries FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_tool_score_log_entries IS 'Tool scores that gave the learner no points or took them away, so that staff can see why. One row per line item, learner and outcome, however often the tool sends. Rows expire.';
COMMENT ON COLUMN lti_tool_score_log_entries.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_tool_score_log_entries.lti_tool_resource_link_id IS 'The link of the exercise the scores were for. Its id is also the id of the line item that the tool sees.';
COMMENT ON COLUMN lti_tool_score_log_entries.user_id IS 'The learner the scores were for. Null when the message could not be read or named nobody known.';
COMMENT ON COLUMN lti_tool_score_log_entries.outcome IS 'What became of the scores: why they were refused or not used, or cleared. The names are in the code.';
COMMENT ON COLUMN lti_tool_score_log_entries.tool_timestamp IS 'The time the tool gave the latest of the scores.';
COMMENT ON COLUMN lti_tool_score_log_entries.score_given IS 'The latest of the scores as the tool sent it. Null when the message had none.';
COMMENT ON COLUMN lti_tool_score_log_entries.score_maximum IS 'The maximum the tool sent with it.';
COMMENT ON COLUMN lti_tool_score_log_entries.times_received IS 'How many such scores have come.';
COMMENT ON COLUMN lti_tool_score_log_entries.first_received_at IS 'When the first of them came.';
COMMENT ON COLUMN lti_tool_score_log_entries.last_received_at IS 'When the latest of them came. The row expires a set time after this.';
COMMENT ON COLUMN lti_tool_score_log_entries.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_tool_score_log_entries.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_tool_score_log_entries.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_tool_notices (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  lti_tool_registration_id UUID NOT NULL REFERENCES lti_tool_registrations(id),
  user_id UUID NOT NULL REFERENCES users(id),
  shows_name BOOLEAN NOT NULL,
  shows_email BOOLEAN NOT NULL,
  shows_link BOOLEAN NOT NULL,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE UNIQUE INDEX lti_tool_notices_tool_user ON lti_tool_notices (lti_tool_registration_id, user_id, deleted_at) NULLS NOT DISTINCT;
CREATE INDEX lti_tool_notices_user_id ON lti_tool_notices (user_id);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_tool_notices FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_tool_notices IS 'Which users have been shown, and continued past, the notice about what an external tool receives about them. This is not a consent. A tool gets no launch from a learner without a row, and a name or an email only if the row says that the notice named it.';
COMMENT ON COLUMN lti_tool_notices.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_tool_notices.lti_tool_registration_id IS 'The tool the notice was about.';
COMMENT ON COLUMN lti_tool_notices.user_id IS 'The user who saw the notice.';
COMMENT ON COLUMN lti_tool_notices.shows_name IS 'Whether the notice said that the tool receives the name of the user.';
COMMENT ON COLUMN lti_tool_notices.shows_email IS 'Whether the notice said that the tool receives the email address of the user.';
COMMENT ON COLUMN lti_tool_notices.shows_link IS 'Whether the notice said that the tool receives the title of the link the user opens and the address of its page. False for the notice before a content picker, which receives neither.';
COMMENT ON COLUMN lti_tool_notices.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_tool_notices.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_tool_notices.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_access_tokens (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  digest BYTEA NOT NULL UNIQUE CHECK (octet_length(digest) = 32),
  lti_tool_registration_id UUID NOT NULL REFERENCES lti_tool_registrations(id),
  scopes TEXT [] NOT NULL,
  expires_at TIMESTAMP WITH TIME ZONE NOT NULL,
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE
);
CREATE INDEX lti_access_tokens_expires_at ON lti_access_tokens (expires_at);
CREATE INDEX lti_access_tokens_registration_id ON lti_access_tokens (lti_tool_registration_id);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_access_tokens FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_access_tokens IS 'Access tokens issued to tools for the platform''s services.';
COMMENT ON COLUMN lti_access_tokens.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_access_tokens.digest IS 'HMAC-SHA-256 of the token. The token itself is not stored.';
COMMENT ON COLUMN lti_access_tokens.lti_tool_registration_id IS 'The tool the token was issued to.';
COMMENT ON COLUMN lti_access_tokens.scopes IS 'The scopes granted.';
COMMENT ON COLUMN lti_access_tokens.expires_at IS 'When the token stops working.';
COMMENT ON COLUMN lti_access_tokens.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_access_tokens.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_access_tokens.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

CREATE TABLE lti_launches (
  id UUID DEFAULT uuid_generate_v4() PRIMARY KEY,
  role lti_role NOT NULL,
  lti_platform_registration_id UUID REFERENCES lti_platform_registrations(id),
  lti_platform_deployment_id UUID REFERENCES lti_platform_deployments(id),
  lti_tool_registration_id UUID REFERENCES lti_tool_registrations(id),
  message_type TEXT,
  target TEXT,
  outcome lti_launch_outcome NOT NULL,
  error_code TEXT,
  error_detail TEXT,
  claims JSONB,
  user_id UUID REFERENCES users(id),
  created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  updated_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT now(),
  deleted_at TIMESTAMP WITH TIME ZONE,
  CONSTRAINT lti_launches_role_check CHECK (
    CASE role
      WHEN 'tool' THEN lti_tool_registration_id IS NULL
      WHEN 'platform' THEN num_nonnulls(lti_platform_registration_id, lti_platform_deployment_id) = 0
    END
  ),
  CONSTRAINT lti_launches_error_code_check CHECK ((outcome = 'rejected') = (error_code IS NOT NULL))
);
CREATE INDEX lti_launches_created_at ON lti_launches (created_at DESC);
CREATE INDEX lti_launches_platform_registration ON lti_launches (lti_platform_registration_id, created_at DESC);
CREATE INDEX lti_launches_tool_registration ON lti_launches (lti_tool_registration_id, created_at DESC);
CREATE INDEX lti_launches_user_id ON lti_launches (user_id, created_at DESC);
CREATE TRIGGER set_timestamp BEFORE
UPDATE ON lti_launches FOR EACH ROW EXECUTE PROCEDURE trigger_set_timestamp();
COMMENT ON TABLE lti_launches IS 'Every launch attempt in either role, refused ones included. Never holds a name or an email.';
COMMENT ON COLUMN lti_launches.id IS 'A unique, stable identifier for the record.';
COMMENT ON COLUMN lti_launches.role IS 'Which side of the launch this app was on.';
COMMENT ON COLUMN lti_launches.lti_platform_registration_id IS 'The platform that launched this app. Null when unknown and in the platform role.';
COMMENT ON COLUMN lti_launches.lti_platform_deployment_id IS 'The platform''s deployment. Null when unknown and in the platform role.';
COMMENT ON COLUMN lti_launches.lti_tool_registration_id IS 'The tool that was launched. Null in the tool role.';
COMMENT ON COLUMN lti_launches.message_type IS 'The LTI message type, if the attempt got that far.';
COMMENT ON COLUMN lti_launches.target IS 'What the launch was to open, as <kind>:<uuid>, if the attempt got that far.';
COMMENT ON COLUMN lti_launches.outcome IS 'How the attempt ended.';
COMMENT ON COLUMN lti_launches.error_code IS 'Why it was refused. Mirrors LtiErrorCode in headless-lms; text, so that a new code needs no migration.';
COMMENT ON COLUMN lti_launches.error_detail IS 'More about the refusal, for admins.';
COMMENT ON COLUMN lti_launches.claims IS 'The claims of the launch message, for admins, without names, emails and anything else not allowlisted in headless-lms. Holds the sub, so it is cleared when the account is deleted. Null if the attempt did not get that far.';
COMMENT ON COLUMN lti_launches.user_id IS 'The account here, if known. Cleared when the account is deleted.';
COMMENT ON COLUMN lti_launches.created_at IS 'Timestamp when the record was created.';
COMMENT ON COLUMN lti_launches.updated_at IS 'Timestamp when the record was last updated. The field is updated automatically by the set_timestamp trigger.';
COMMENT ON COLUMN lti_launches.deleted_at IS 'Timestamp when the record was deleted. If null, the record is not deleted.';

ALTER TABLE exercises
ADD COLUMN uses_lti_tool BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE exercises
ADD CONSTRAINT lti_exercise_settings CHECK (
    NOT uses_lti_tool
    OR (
      exam_id IS NULL
      AND NOT needs_peer_review
      AND NOT needs_self_review
      AND NOT limit_number_of_tries
    )
  );
COMMENT ON COLUMN exercises.uses_lti_tool IS 'Whether an external LTI tool provides and scores the exercise. Never changes after creation.';

-- Tasks of LTI exercises use this type.
ALTER TABLE exercise_services
ADD CONSTRAINT slug_not_reserved CHECK (slug <> 'lti-tool');

ALTER TYPE email_template_type
ADD VALUE IF NOT EXISTS 'lti_failure_digest';
