# LTI 1.3

This app speaks LTI 1.3 in both roles:

- **Tool role**: another platform, such as Moodle, launches this app.
- **Platform role**: this app launches an external tool.

This page is for developers: where the code is, and which rules it keeps. See also [what is implemented](./lti-conformance.md), [how to connect Moodle and tools](./lti-moodle-setup.md) and [instructions for teachers and learners](./lti-instructions.md).

`HL` is `services/headless-lms`, `MF` is `services/main-frontend/src`.

## Where code goes

| Code                                                               | Place                                                  |
| ------------------------------------------------------------------ | ------------------------------------------------------ |
| Wire formats and validation. No database, no models crate, no I/O  | `HL/lti/src/protocol`                                  |
| Signing, remote keys, Redis stores, launch log                     | `HL/lti/src/{keys,state,audit}.rs`                     |
| Logic of each role                                                 | `HL/lti/src/{tool,delivery,score_sources,platform}`    |
| SQL, one module per table                                          | `HL/models/src/lti`                                    |
| Endpoints that other systems call, `/api/v0/lti`                   | `HL/server/src/controllers/lti`                        |
| Endpoints that our own pages call, `/api/v0/main-frontend/lti`     | `HL/server/src/controllers/main_frontend/lti`          |
| Endpoints of the editor                                            | `HL/server/src/controllers/cms/lti_tool_links.rs`      |
| Mock platform, `/api/v0/mock-lti-platform`, only under `TEST_MODE` | `HL/server/src/controllers/mock_lti_platform`          |
| Requests to URLs that someone else supplied                        | `HL/utils/src/safe_fetch.rs`                           |
| Paths of frontend pages                                            | `shared-module/packages/common/src/utils/ltiRoutes.ts` |

The `headless-lms-lti` crate has no actix dependency. Code that needs actix, such as extractors, cookies and HTML responses, stays in the server crate.

The tables are described by the modules in [`HL/models/src/lti`](../services/headless-lms/models/src/lti) and by the comments in the [migrations](../services/headless-lms/migrations). Columns named `deployment_id` and `resource_link_id` hold the platform's own ids; columns that point to our rows start with `lti_`.

## Parts

Crate modules are in `HL/lti/src`, pages in `MF/app`, components in `MF/components/lti`, seeds in `HL/server/src/programs/seed/seed_lti` and system tests in `system-tests/src/tests/lti`.

**Platforms that launch this app** (seed `entry.rs`, system tests `entry/`): launches, account links, publications, the content picker, and registering this app with a platform.

- Crate: `tool/`, with one file per message type in `tool/messages` and per kind of content in `tool/targets`
- Pages: `(layout)/lti/continue`, `(no-layout)/lti/deep-link`, `(layout)/manage/lti/{platforms,user-links}`
- Components: `course/`, `exam/`, `userLinks/`, `registrations/`

**Scores to platforms** (seed `grades.rs`, system tests `grades/`): computing and sending scores, and the logs.

- Crate: `delivery/`, `score_sources/`
- Programs in `HL/server/src/programs`: `lti_syncer` sends scores, `lti_reaper` cleans up daily, `lti_failure_digest` mails global admins daily about scores that do not arrive. The mail needs an English email template of type `lti_failure_digest`.
- Pages: `(layout)/manage/lti/launches`, `(layout)/manage/courses/[id]/other/lti`
- Components: `course/`, `exam/`, `scores/`, `diagnostics/`, `health/`

**Launching external tools** (seed `platform.rs`, system tests `platform/`): registrations, tools on course pages, picking content in a tool, and the notice before the first launch.

- Crate: `platform/{launch,claims,links,deep_link,registration,notice}.rs`
- Pages: `(layout)/manage/lti/tools`
- Block: `MF/components/course-material/ContentRenderer/moocfi/LtiToolBlock`. `ToolFrame` in the shared module decides what a framed tool may do.
- Editor: `services/cms/src/blocks/LtiTool`, `services/cms/src/components/lti`

**Services for tools, and exercises that use a tool** (seed `services.rs`, system tests `services/`): tokens, line items, scores from tools, and the check whether a tool answers.

- Crate: `platform/{token,ags,exercise,tool_check}.rs`
- Components: `exercise/`, `line-items/`
- Editor: `services/cms/src/blocks/Exercise/ExerciseTask`

## Configuration

| Variable                           | Default   | Meaning                                                                                                                                                             |
| ---------------------------------- | --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `LTI_ENABLED`                      | off       | Turns LTI on. While it is off, nobody sees anything about LTI, see below.                                                                                           |
| `LTI_TOOLS_ENABLED`                | off       | Lets courses open external tools: mounts the protocol endpoints of the platform role, offers tools in the editors and shows their admin pages. Needs `LTI_ENABLED`. |
| `LTI_RSA_PRIVATE_PEM`              |           | The signing key. The server does not start without it once LTI is enabled.                                                                                          |
| `LTI_RSA_PREVIOUS_PUBLIC_PEM`      |           | A second public key to publish beside the current one: the next or the previous one, see below.                                                                     |
| `LTI_SYNCER_REQUESTS_PER_MINUTE`   | 60        | Most requests the syncer sends to one platform in a minute. Set the same value for the server, which estimates sending times from it.                               |
| `LTI_SYNCER_GIVE_UP_AFTER_DAYS`    | 7         | How long the syncer retries a score that the platform refuses.                                                                                                      |
| `LTI_RETENTION_DAYS`               | 180       | How long launch, service call and tool score logs, and removed account links, are kept.                                                                             |
| `LTI_PLATFORM_NAME`                | `MOOC.fi` | The platform name tools see in a launch.                                                                                                                            |
| `LTI_PLATFORM_PRODUCT_FAMILY_CODE` | `moocfi`  | The product code tools see in a launch.                                                                                                                             |
| `LTI_PLATFORM_GUID`                |           | The platform id tools see in a launch. The host of the base URL when unset.                                                                                         |
| `LTI_ALLOW_LOCAL_TARGETS`          | off       | Lets registrations point at plain HTTP and private addresses. Has no effect outside `TEST_MODE`.                                                                    |

While `LTI_ENABLED` is off, the endpoints of both roles and `/api/v0/main-frontend/lti` are not mounted, apart from its `/status`. Pages ask that through `useLtiEnabled`, in main-frontend and in cms, and treat a failed request as off. Put new views behind it: `IfLtiEnabled` for a section and `withLtiEnabled` for a page, which then shows the normal not-found page. Nothing is deleted while LTI is off: the editor keeps tool blocks as they are, and account deletion and `lti_reaper` work as usual. No scores and no failure digest are sent.

Our public keys are at `/api/v0/lti/tool/jwks.json` and `/api/v0/lti/platform/jwks.json`.

To rotate the key:

1. Publish the new public key in `LTI_RSA_PREVIOUS_PUBLIC_PEM`, and wait at least a day. Many platforms and tools keep a key set for hours, and some do not refetch it when they meet a new key.
2. Sign with the new key, and publish the old public key in `LTI_RSA_PREVIOUS_PUBLIC_PEM`.
3. Remove the old key after a day.

The ingress may log whole addresses. That includes the `token` of a registration link, which works once and which our own logs leave out.

## How a launch works

**A platform launches us.**

1. `/login` stores a one-time state, sets a cookie for this browser and sends the browser to the platform.
2. `/launch` checks the signed message, finds what the `target` custom parameter names, and stores the launch in Redis for 30 minutes.
3. The continue page asks the learner to sign in and, the first time, to connect the accounts. `tool/continue_launch.rs` decides each step.
4. The content opens. In the same transaction the learner is recorded under the platform's link, which gives access to a published course and lets scores be sent.

What opens depends only on `target`, never on the resource link id, so a link copied inside the platform keeps working. Its forms are in `HL/models/src/lti/target.rs`. A course or an exercise opens in the learner's language version.

**We launch a tool.** `platform/launch.rs` does it in two steps, with a record in Redis between them: `begin` shows the notice if it is needed and starts the tool's login, and `authorize` signs the message when the tool comes back. Picking content in a tool is a launch too, and `platform/deep_link.rs` receives the answer.

## How a score travels

**To a platform.**

1. Code that changes a result leaves a note in `lti_score_changes`, in its own transaction. A note may cover too much, because an unchanged score is not sent.
2. The syncer turns notes into due rows of `lti_scores`, one row per learner and link.
3. For a due row it computes the score (`score_sources/`), makes sure that the grade column is the link's own (`delivery/line_items.rs`), and sends the score only if it differs from what the platform has accepted. The column is also checked when no score is ready, so a wrong one shows soon after a launch, which makes the learner's row due.
4. It looks at every row again after a day, so a change that nothing noted is repaired.

Failures pause the link or the whole platform, and `delivery/syncer.rs` holds the rules. While a platform does not answer, no score is given up.

**From a tool.** The tool gets a token from `/token` and posts to the line item of the exercise. `platform/ags.rs` checks the message, and `platform/exercise.rs` turns it into a grading. Scores that are not used go to `lti_tool_score_log_entries`, which staff see on the course's LTI page.

## Rules that always hold

Tests are named without their path; search for the name.

| Rule                                                                                                                                              | Enforced by                                                     | Test                                                                                                                    |
| ------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| A launch never signs anyone in and never grants a role. Nothing is stored about an account before the learner confirms the link.                  | `continue_launch::proceed`, `linking::link`                     | `an_unlinked_launch_stores_nothing_until_confirmed`                                                                     |
| A launch never enrolls into an exam. It enrolls into a course only if that asks the learner nothing.                                              | `tool/targets/in_course.rs`, `tool/targets/exam.rs`             | `an_exam_opens_its_page_and_enrolls_into_nothing`, `enrolling_never_changes_what_the_learner_chose_or_skips_a_question` |
| An account link is one to one within a registration, and never made by email.                                                                     | `linking::link`                                                 | `links_are_one_to_one_within_a_registration`                                                                            |
| After an exam, only an admin can remove the link, and deleting the account does not remove it. Otherwise the exam could be taken again.           | `linking::unlink`, `lti_user_links::delete_for_deleted_account` | `a_link_that_opened_an_exam_is_removed_only_by_an_admin`, `a_deleted_account_with_exam_history_cannot_be_replaced`      |
| A waiting launch opens only in the browser that started it. The platform and the target are checked again at every step.                          | `state::LaunchTicket`, `linking::active_platform`               | `a_wrong_browser_never_finds_a_launch`, `a_platform_deactivated_while_a_launch_waits_is_refused`                        |
| Reading a course without connecting an account records nothing.                                                                                   | `continue_launch::before_sign_in`                               | `a_public_course_can_be_read_or_linked_and_reading_records_nothing`                                                     |
| Our token and scores go only to the platform's own origins or those an admin has listed, over HTTPS, without following redirects.                 | `linking::service_url_on_platform`                              | `an_address_is_checked_against_the_platforms_site_before_every_score`, `a_redirect_is_not_followed`                     |
| A score goes only to a grade column that the platform says belongs to the link, because a learner may be able to change which one a launch names. | `line_items::ensure`                                            | `another_links_column_gets_no_scores`                                                                                   |
| No exam score leaves before the exam has ended and, if graded by hand, every grade is published.                                                  | `score_sources::exam::score`                                    | `nothing_leaves_before_the_exam_has_ended`, `a_manually_graded_exam_waits_until_every_answer_has_a_published_decision`  |
| Points on a platform are removed only for a reason, such as a reset.                                                                              | `ScoreSyncer::decide`                                           | `points_that_are_gone_without_a_cause_stay_on_the_platform`                                                             |
| A review of a completion shows nothing on the platform, because only a suspicion of cheating is reviewed.                                         | `score_sources::completion::score`                              | `a_pass_that_goes_to_review_stays_and_another_link_gets_a_course_in_progress`                                           |
| A replay check that cannot reach Redis fails the request.                                                                                         | `state::LtiStateStore`                                          | `an_unreachable_redis_is_an_error_everywhere`, `an_unreachable_replay_check_fails_the_request`                          |
| The launch log holds no name or email, and only the claims on an allowlist.                                                                       | `redaction::redacted_claims`                                    | `only_the_allowlist_survives`                                                                                           |
| A tool gets a name or email only if an admin allows it and the learner has continued past a notice that says so.                                  | `notice::is_covered`, `platform/claims.rs`                      | `no_way_of_opening_a_tool_skips_the_notice`, `personal_data_needs_both_the_tools_setting_and_the_notice`                |
| A tool reaches only the line items of links that can launch it now, and scores only learners who have opened that link.                           | `links::gives_access`, `ScoredExercise::refusal_for`            | `every_service_needs_its_scope_and_an_own_line_item`, `scores_are_refused_when_the_learner_or_the_tool_may_not`         |
| Deleting an account covers every LTI table with a `user_id`.                                                                                      | `user_data::delete_all`                                         | `every_table_with_a_user_is_covered`                                                                                    |

When you write such code:

- Every address that a registration or a message supplies goes through `safe_fetch`.
- Look up a platform by issuer and client id together, never by issuer alone.
- The message type of a launch proves no role: a learner can choose it on some platforms.
- Code that writes to `course_module_completions` calls `lti_score_changes::completions_changed` in the same transaction.
- A new claim is stored in the launch log only after you add it to the allowlist. A custom parameter's value is never stored.

## Error codes

The launch log and the error pages show a code. [`error_code.rs`](../services/headless-lms/lti/src/protocol/error_code.rs) lists them with their meanings. Never rename one: the log keeps old rows. Learners are told what to do about the code's `LtiProblem`; the code and the reference are for support. `LtiErrorCode::because` adds a detail that only the logs show.

## Dynamic registration

A platform can register this app through a single-use link. `tool/registration.rs` makes the link, asks the platform and stores the answer, and `main_frontend/lti/registrations/platforms.rs` has the admin's endpoints.

- The link is good for 7 days. A new link or any edit of the draft cancels it, and opening it spends it before the platform is asked.
- Every address must be on the origin of the platform's issuer or on one that the admin listed on the draft. Nothing the platform sends adds an origin.
- The registration stays pending until a global admin activates it.

Tools are registered by hand. `GRANTABLE_SCOPES` in `platform/token.rs` decides what an admin can allow a tool.

## Adding a message type

Add it to `LtiMessageType` in `protocol/message_type.rs`. The compiler points to the matches on it, but not to the list in `from_str` there or the other places below.

- For one that this app receives: its required claims in `protocol/validation.rs`, a file in `tool/messages`, and the list that `tool/registration.rs` sends to platforms.
- For one that this app sends: a `LaunchPurpose` in `platform/launch.rs`. `counts_as_opening` there decides whether the launch lets the tool send scores for the learner.

## Development

- The development and test clusters turn LTI on in `kubernetes/{dev,test}/headless-lms/env.yml`.
- Never edit a migration that has been merged; add a new one. Migrations add no rows and no views.
- Never edit generated files by hand. Run `bin/generate-bindings` for the API clients and `bin/sqlx-prepare` for the `.sqlx` cache.
- Run database tests against temporary databases: set `DATABASE_URL` and `DATABASE_URL_TEST`, and run `sqlx database setup` against both.
- Tests against Redis set `REDIS_URL` and use random keys.
- Seed only inside the LTI organization, so that no other spec's screenshots change. Platforms are the exception, because they belong to no organization.

## Translations

LTI strings live in `lti.json`, in all six locales. Read them with `useTranslation(LTI_NS)`. Column names and plain buttons that several parts use start with `common-`. Start every other key with the prefix of its part:

| Part                                          | Prefixes                                                                                                   |
| --------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| Shared                                        | `common-`, `nav-`, and the key `numbered-name`                                                             |
| Platforms that launch this app                | `launch-`, `picker-`, `link-`, `user-links-admin-`, `signup-`, `read-`, `publish-`                         |
| Scores to platforms                           | `course-score-`, `report-mode-`, `grade-sync-`, `score-failure-`, `score-stop-`, `health-`, `diagnostics-` |
| Launching external tools                      | `registration-`, `tool-block-`                                                                             |
| Services for tools, and exercises with a tool | `exercise-`, `line-item-`, `tool-health-`                                                                  |
