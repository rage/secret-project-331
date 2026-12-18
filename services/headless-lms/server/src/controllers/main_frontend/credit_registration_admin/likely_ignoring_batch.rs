//! The batch tool over registrations waiting for a student number whose student pressed "I have
//! enrolled": moving those matched to one person on their course code's enrollment list to
//! `likely_ignoring_linking_emails`, and marking those nobody resembles not enrolled.
//!
//! A run computes every row again from live enrollment lists and acts only on the confirmed rows
//! still in the group they were confirmed in.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_credit_registration::account_linking::{
    ListedEnrolee, ManualActionContext, list_code_enrolees,
};
use headless_lms_models::credit_registration_account_linking_emails::{
    self, LikelyIgnoringPerson, LinkingMailSource,
};
use headless_lms_models::credit_registration_admin_actions::GLOBAL_ADMIN_ROLE;
use headless_lms_models::credit_registrations::{self, WaitingPresser};
use headless_lms_models::library::credit_registration::likely_ignoring::{
    LikelyIgnoringJudgment, LikelyIgnoringMarkOutcome, LikelyIgnoringRecipients,
    count_earlier_linking_mails, mark_likely_ignoring,
};
use headless_lms_models::library::credit_registration::old_account::mask_email;
use headless_lms_utils::secret_string::expose_option;
use secrecy::ExposeSecret;
use utoipa::ToSchema;

use super::authorize_credit_registration_admin;
use super::ledger::{
    AdminCreditRegistrationAction, AdminTransitionOutcome, TransitionOptions, transition_one,
};
use crate::domain::credit_registration::linking_candidates::{
    AccountIdentity, LikelyIgnoringEvidence, LinkingCandidateSimilarity, MatchConfidence,
    SisuAddressKind, matched_sisu_address, similarities,
};
use crate::domain::credit_registration::linking_mail_resend::{
    ensure_account_linking_enabled, resolve_linking_mail_source,
};
use crate::prelude::*;

/// Marks the tool's study registry calls in the call log.
const BATCH_CALLER: &str = "admin-likely-ignoring-batch";

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminLikelyIgnoringBatchRunPayload {
    /// The weakest confidence level a match is acted on at.
    pub min_confidence: MatchConfidence,
    /// Whether rows nobody on the enrollment list resembles are marked not enrolled.
    pub mark_not_enrolled: bool,
    /// The rows the preview showed as matched or not enrolled and the admin confirmed.
    pub rows: Vec<AdminLikelyIgnoringBatchConfirmedRow>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminLikelyIgnoringBatchConfirmedRow {
    pub credit_registration_id: Uuid,
    /// The group the admin confirmed the row in; the run acts only if it computes the same one.
    pub group: AdminLikelyIgnoringBatchGroup,
}

/// Which group of the preview a row is in.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Hash, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdminLikelyIgnoringBatchGroup {
    /// Exactly one person with no account linked matches at the chosen level or stronger, and no
    /// other waiting account matches that person at the chosen level.
    Matched,
    /// Nobody on the enrollment list resembles the student at all.
    NotEnrolled,
    /// More than one person matches at the chosen level, or another account claims the one person:
    /// a waiting account matching them at it too, or one already judged likely ignoring as them.
    /// Never acted on.
    SeveralPossible,
    /// Left for someone to look into by hand; `hand_check_reason` says why.
    HandCheck,
}

/// Why a row is left for a hand check.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdminLikelyIgnoringHandCheckReason {
    /// The best match's student number is linked to another account: the old-account case.
    LinkedToAnotherAccount,
    /// The best match is weaker than the chosen level.
    BelowChosenLevel,
    /// Someone shares a name or an email username with the student, but not enough for any level.
    NoConfidentMatch,
    /// Nobody resembles the student, and the run does not mark such rows not enrolled.
    NobodySimilar,
    NoCourseCode,
    /// The study registry gave no usable enrollment list for the code.
    StudyRegistryUnavailable,
}

/// One row of the preview, with every address masked.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminLikelyIgnoringBatchRow {
    pub credit_registration_id: Uuid,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub masked_email: Option<String>,
    pub course_name: String,
    pub course_code: Option<String>,
    /// The row at each level, strongest first.
    pub at_levels: Vec<AdminLikelyIgnoringBatchRowAtLevel>,
}

/// What the batch makes of one row at `min_confidence`, with rows nobody resembles marked not
/// enrolled.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminLikelyIgnoringBatchRowAtLevel {
    pub min_confidence: MatchConfidence,
    pub group: AdminLikelyIgnoringBatchGroup,
    pub hand_check_reason: Option<AdminLikelyIgnoringHandCheckReason>,
    /// The person the row rests on; `None` when there is none, and for several possible people.
    pub sisu_first_names: Option<String>,
    pub sisu_last_name: Option<String>,
    /// The Sisu address a fresh link would go to.
    pub masked_sisu_address: Option<String>,
    /// The row's best level.
    pub confidence: Option<MatchConfidence>,
    /// On a several-possible row, whether more than one person matches; otherwise another account
    /// claims the one person.
    pub has_several_possible_people: bool,
    /// Linking emails already sent to the person shown for this course; nonzero picks the
    /// earlier-emails text over the first-contact one.
    pub earlier_linking_email_count: i64,
    /// Emails without a link the move would send; the link is not counted.
    pub notice_recipient_count: i64,
    /// Which Sisu address of the person shown the account's address matches, in full or before
    /// the `@`.
    pub matched_sisu_address: Option<SisuAddressKind>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminLikelyIgnoringBatchPreview {
    /// Every row in scope, grouped by the frontend.
    pub rows: Vec<AdminLikelyIgnoringBatchRow>,
    /// When the enrollment lists were fetched; a run fetches them again.
    pub fetched_at: DateTime<Utc>,
}

/// What the run did to one row it was given.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdminLikelyIgnoringBatchRunOutcome {
    MarkedLikelyIgnoring,
    MarkedNotEnrolled,
    /// Computed again into another group than the confirmed one, or out of scope altogether.
    NoLongerQualifies,
    /// It still qualified, but the move was refused when taken: the row moved on in between.
    Refused,
    /// The move errored and changed nothing; the server log has the error.
    Failed,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminLikelyIgnoringBatchRunRow {
    pub credit_registration_id: Uuid,
    pub outcome: AdminLikelyIgnoringBatchRunOutcome,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, ToSchema)]
pub struct AdminLikelyIgnoringBatchRunResult {
    pub rows: Vec<AdminLikelyIgnoringBatchRunRow>,
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/likely-ignoring-batch/preview` - What the batch
tool would do with every registration waiting for a student number whose student pressed "I have
enrolled", read-only, at every confidence level.

Lists each course code's enrollment list live, once per code. Stores nothing beyond the call log.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/likely-ignoring-batch/preview",
    operation_id = "adminPreviewLikelyIgnoringBatch",
    tag = "credit-registration-admin",
    responses(
        (status = 200, description = "Every row in scope, with its group at each level", body = AdminLikelyIgnoringBatchPreview),
        (status = 400, description = "Account linking is switched off")
    )
)]
pub async fn admin_preview_likely_ignoring_batch(
    user: AuthUser,
    pool: web::Data<PgPool>,
    app_conf: web::Data<ApplicationConfiguration>,
    suotar_client: web::Data<headless_lms_utils::services::suotar::SuotarClient>,
) -> ControllerResult<web::Json<AdminLikelyIgnoringBatchPreview>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;
    ensure_account_linking_enabled(&app_conf)?;
    let pressers = credit_registrations::get_waiting_pressers(&mut conn, None, None).await?;
    drop(conn);

    let ctx = ManualActionContext::new(&pool, &suotar_client, BATCH_CALLER);
    info!(actor = %user.id, rows = pressers.len(), "Admin previewing the likely-ignoring batch");
    let fetched_at = Utc::now();
    let rosters = list_rosters(&ctx, &pressers).await?;
    let mut conn = pool.acquire().await?;
    let judged =
        credit_registration_account_linking_emails::get_likely_ignoring_persons(&mut conn).await?;
    let matched = match_pressers(&pressers, &rosters);
    let claims = claims_by_person(&matched, &judged);
    let assessed_by_level: Vec<(MatchConfidence, Vec<Assessed<'_>>)> = MatchConfidence::ALL
        .into_iter()
        .map(|level| (level, assess(&matched, &claims, level, true)))
        .collect();
    let shown_pairs: Vec<(String, Uuid)> = assessed_by_level
        .iter()
        .flat_map(|(_, assessed)| assessed)
        .filter_map(Assessed::shown_pair)
        .collect();
    let earlier_counts = count_earlier_linking_mails(&mut conn, &shown_pairs).await?;

    let mut rows: Vec<AdminLikelyIgnoringBatchRow> = pressers.iter().map(base_row).collect();
    for (level, assessed) in &assessed_by_level {
        for (row, out) in assessed.iter().zip(rows.iter_mut()) {
            out.at_levels.push(row.at_level(*level, &earlier_counts));
        }
    }
    token.authorized_ok(web::Json(AdminLikelyIgnoringBatchPreview {
        rows,
        fetched_at,
    }))
}

fn base_row(presser: &WaitingPresser) -> AdminLikelyIgnoringBatchRow {
    AdminLikelyIgnoringBatchRow {
        credit_registration_id: presser.credit_registration_id,
        first_name: presser.first_name.clone(),
        last_name: presser.last_name.clone(),
        masked_email: presser.email.as_deref().map(mask_email),
        course_name: presser.course_name.clone(),
        course_code: presser.uh_course_code.clone(),
        at_levels: Vec::with_capacity(MatchConfidence::ALL.len()),
    }
}

/**
POST `/api/v0/main-frontend/credit-registration-admin/likely-ignoring-batch/run` - Takes the batch
tool's actions on the confirmed rows that still qualify.

Every row is computed again from live enrollment lists first. A matched row moves to
`likely_ignoring_linking_emails` with its emails; a row nobody resembles is marked not enrolled with
its email, if the run marks those. Each action is audited per row with a shared batch id.
*/
#[instrument(skip_all)]
#[utoipa::path(
    post,
    path = "/likely-ignoring-batch/run",
    operation_id = "adminRunLikelyIgnoringBatch",
    tag = "credit-registration-admin",
    request_body = AdminLikelyIgnoringBatchRunPayload,
    responses(
        (status = 200, description = "What happened to each given row", body = AdminLikelyIgnoringBatchRunResult),
        (status = 400, description = "Account linking is switched off, or no rows were given")
    )
)]
pub async fn admin_run_likely_ignoring_batch(
    user: AuthUser,
    pool: web::Data<PgPool>,
    payload: web::Json<AdminLikelyIgnoringBatchRunPayload>,
    app_conf: web::Data<ApplicationConfiguration>,
    suotar_client: web::Data<headless_lms_utils::services::suotar::SuotarClient>,
) -> ControllerResult<web::Json<AdminLikelyIgnoringBatchRunResult>> {
    let mut conn = pool.acquire().await?;
    let token = authorize_credit_registration_admin(&mut conn, user.id).await?;
    ensure_account_linking_enabled(&app_conf)?;
    if payload.rows.is_empty() {
        return Err(controller_err!(
            BadRequest,
            "Select at least one registration.".to_string()
        ));
    }
    let pressers = credit_registrations::get_waiting_pressers(&mut conn, None, None).await?;
    drop(conn);

    let ctx = ManualActionContext::new(&pool, &suotar_client, BATCH_CALLER);
    let batch_id = Uuid::new_v4();
    info!(actor = %user.id, %batch_id, rows = payload.rows.len(), "Admin running the likely-ignoring batch");
    let rosters = list_rosters(&ctx, &pressers).await?;
    let mut conn = pool.acquire().await?;
    let judged =
        credit_registration_account_linking_emails::get_likely_ignoring_persons(&mut conn).await?;
    let matched = match_pressers(&pressers, &rosters);
    let claims = claims_by_person(&matched, &judged);
    let assessed = assess(
        &matched,
        &claims,
        payload.min_confidence,
        payload.mark_not_enrolled,
    );
    let by_id: HashMap<Uuid, &Assessed<'_>> = assessed
        .iter()
        .map(|row| (row.presser.credit_registration_id, row))
        .collect();

    let action = RowAction {
        actor_user_id: user.id,
        batch_id,
        min_confidence: payload.min_confidence,
        base_url: &app_conf.base_url,
    };
    let mut sources: HashMap<Uuid, LinkingMailSource> = HashMap::new();
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    for confirmed in &payload.rows {
        let id = confirmed.credit_registration_id;
        if !seen.insert(id) {
            continue;
        }
        let still_qualifying = by_id
            .get(&id)
            .filter(|row| row.verdict.group == confirmed.group);
        let outcome = match still_qualifying {
            Some(row) => match action.take(&mut conn, &mut sources, row).await {
                Ok(outcome) => outcome,
                Err(error) => {
                    error!(credit_registration_id = %id, %batch_id, ?error, "Likely-ignoring batch row failed");
                    AdminLikelyIgnoringBatchRunOutcome::Failed
                }
            },
            None => AdminLikelyIgnoringBatchRunOutcome::NoLongerQualifies,
        };
        rows.push(AdminLikelyIgnoringBatchRunRow {
            credit_registration_id: id,
            outcome,
        });
    }
    token.authorized_ok(web::Json(AdminLikelyIgnoringBatchRunResult { rows }))
}

/// What every row of one run shares.
struct RowAction<'a> {
    actor_user_id: Uuid,
    batch_id: Uuid,
    min_confidence: MatchConfidence,
    base_url: &'a str,
}

impl RowAction<'_> {
    /// Takes the action of `row`'s group; a group the run never acts on no longer qualifies.
    async fn take(
        &self,
        conn: &mut PgConnection,
        sources: &mut HashMap<Uuid, LinkingMailSource>,
        row: &Assessed<'_>,
    ) -> Result<AdminLikelyIgnoringBatchRunOutcome, ControllerError> {
        let id = row.presser.credit_registration_id;
        Ok(match (row.verdict.group, row.verdict.best) {
            (AdminLikelyIgnoringBatchGroup::Matched, Some(best)) => {
                let course_or_target_id = row.presser.course_or_target_id;
                let source = match sources.get(&course_or_target_id) {
                    Some(source) => *source,
                    None => {
                        let source = resolve_linking_mail_source(conn, course_or_target_id).await?;
                        sources.insert(course_or_target_id, source);
                        source
                    }
                };
                let marked = mark_likely_ignoring(
                    conn,
                    &LikelyIgnoringJudgment {
                        credit_registration_id: id,
                        person: &best.enrolee.person,
                        source,
                        actor_user_id: self.actor_user_id,
                        actor_role: GLOBAL_ADMIN_ROLE,
                        evidence: LikelyIgnoringEvidence::Batch {
                            confidence: best.confidence,
                            min_confidence: self.min_confidence,
                            similarities: &best.similarities,
                            batch_id: self.batch_id,
                        },
                    },
                    self.base_url,
                    false,
                )
                .await?;
                match marked {
                    LikelyIgnoringMarkOutcome::Marked { .. }
                    | LikelyIgnoringMarkOutcome::SharesLiveLink { .. } => {
                        AdminLikelyIgnoringBatchRunOutcome::MarkedLikelyIgnoring
                    }
                    _ => AdminLikelyIgnoringBatchRunOutcome::Refused,
                }
            }
            (AdminLikelyIgnoringBatchGroup::NotEnrolled, _) => {
                let result = transition_one(
                    conn,
                    self.actor_user_id,
                    id,
                    &AdminCreditRegistrationAction::MarkNotEnrolled {
                        message: None,
                        email_student: true,
                    },
                    "",
                    self.base_url,
                    TransitionOptions {
                        batch_id: Some(self.batch_id),
                        ..TransitionOptions::default()
                    },
                )
                .await?;
                match result.outcome {
                    AdminTransitionOutcome::Applied => {
                        AdminLikelyIgnoringBatchRunOutcome::MarkedNotEnrolled
                    }
                    AdminTransitionOutcome::Refused
                    | AdminTransitionOutcome::NoChange
                    | AdminTransitionOutcome::CancelledWithdrawn => {
                        AdminLikelyIgnoringBatchRunOutcome::Refused
                    }
                }
            }
            _ => AdminLikelyIgnoringBatchRunOutcome::NoLongerQualifies,
        })
    }
}

/// One waiting row and what the batch makes of it.
struct Assessed<'a> {
    presser: &'a WaitingPresser,
    verdict: Verdict<'a>,
}

/// A person on the roster who reaches a level for a row's account.
struct LeveledMatch<'a> {
    enrolee: &'a ListedEnrolee,
    confidence: MatchConfidence,
    similarities: Vec<LinkingCandidateSimilarity>,
}

/// What the batch makes of one row at one level.
struct Verdict<'a> {
    group: AdminLikelyIgnoringBatchGroup,
    hand_check_reason: Option<AdminLikelyIgnoringHandCheckReason>,
    /// The match the row rests on; `None` when there is none, and for several possible people.
    best: Option<&'a LeveledMatch<'a>>,
    /// The row's best level, also for several possible people.
    confidence: Option<MatchConfidence>,
    has_several_possible_people: bool,
}

impl<'a> Verdict<'a> {
    fn resting_on(group: AdminLikelyIgnoringBatchGroup, best: &'a LeveledMatch<'a>) -> Self {
        Self {
            group,
            hand_check_reason: None,
            confidence: Some(best.confidence),
            best: Some(best),
            has_several_possible_people: false,
        }
    }

    fn hand_check(
        reason: AdminLikelyIgnoringHandCheckReason,
        best: Option<&'a LeveledMatch<'a>>,
    ) -> Self {
        Self {
            group: AdminLikelyIgnoringBatchGroup::HandCheck,
            hand_check_reason: Some(reason),
            confidence: best.map(|best| best.confidence),
            best,
            has_several_possible_people: false,
        }
    }

    fn not_enrolled() -> Self {
        Self {
            group: AdminLikelyIgnoringBatchGroup::NotEnrolled,
            hand_check_reason: None,
            best: None,
            confidence: None,
            has_several_possible_people: false,
        }
    }

    fn several_possible_people(best_level: MatchConfidence) -> Self {
        Self {
            group: AdminLikelyIgnoringBatchGroup::SeveralPossible,
            hand_check_reason: None,
            best: None,
            confidence: Some(best_level),
            has_several_possible_people: true,
        }
    }
}

impl Assessed<'_> {
    /// The person the preview shows and the course or target, as the earlier mails are counted by.
    fn shown_pair(&self) -> Option<(String, Uuid)> {
        let best = self.verdict.best?;
        Some((
            best.enrolee.person.person_id.expose_secret().to_owned(),
            self.presser.course_or_target_id,
        ))
    }

    fn at_level(
        &self,
        min_confidence: MatchConfidence,
        earlier_counts: &HashMap<(String, Uuid), i64>,
    ) -> AdminLikelyIgnoringBatchRowAtLevel {
        let verdict = &self.verdict;
        let person = verdict.best.map(|best| &best.enrolee.person);
        let recipients = person.and_then(|person| {
            LikelyIgnoringRecipients::plan(
                expose_option(&person.primary_email),
                expose_option(&person.secondary_email),
                self.presser.email.as_deref(),
            )
        });
        AdminLikelyIgnoringBatchRowAtLevel {
            min_confidence,
            group: verdict.group,
            hand_check_reason: verdict.hand_check_reason,
            sisu_first_names: person
                .and_then(|person| expose_option(&person.first_names))
                .map(str::to_owned),
            sisu_last_name: person
                .and_then(|person| expose_option(&person.last_name))
                .map(str::to_owned),
            masked_sisu_address: recipients
                .as_ref()
                .map(|recipients| recipients.masked_sisu_address.clone()),
            confidence: verdict.confidence,
            has_several_possible_people: verdict.has_several_possible_people,
            earlier_linking_email_count: self
                .shown_pair()
                .and_then(|pair| earlier_counts.get(&pair).copied())
                .unwrap_or(0),
            notice_recipient_count: recipients
                .as_ref()
                .map_or(0, LikelyIgnoringRecipients::notice_count),
            matched_sisu_address: person
                .and_then(|person| matched_sisu_address(&self.presser.into(), person)),
        }
    }
}

type Rosters = BTreeMap<String, Option<Vec<ListedEnrolee>>>;

/// Lists the enrollment list of every course code the pressers wait on, each code once.
async fn list_rosters(
    ctx: &ManualActionContext<'_>,
    pressers: &[WaitingPresser],
) -> Result<Rosters, ControllerError> {
    let codes: BTreeSet<&str> = pressers
        .iter()
        .filter_map(|presser| presser.uh_course_code.as_deref())
        .collect();
    let mut rosters = Rosters::new();
    for code in codes {
        rosters.insert(code.to_owned(), list_code_enrolees(ctx, code).await?);
    }
    Ok(rosters)
}

/// One presser's matches on their code's enrollment list. Worked out once per request: only which
/// of them meet the chosen level depends on it.
struct PresserMatches<'a> {
    presser: &'a WaitingPresser,
    listing: Listing<'a>,
}

enum Listing<'a> {
    NoCourseCode,
    StudyRegistryUnavailable,
    Listed {
        /// Everyone on the list who reaches a confidence level.
        matches: Vec<LeveledMatch<'a>>,
        /// Whether anyone on the list shares a name or an email username with the student.
        is_anyone_similar: bool,
    },
}

fn match_pressers<'a>(
    pressers: &'a [WaitingPresser],
    rosters: &'a Rosters,
) -> Vec<PresserMatches<'a>> {
    pressers
        .iter()
        .map(|presser| {
            let listing = match presser.uh_course_code.as_deref() {
                None => Listing::NoCourseCode,
                Some(code) => match rosters.get(code).and_then(Option::as_deref) {
                    None => Listing::StudyRegistryUnavailable,
                    Some(roster) => listing_of(presser, roster),
                },
            };
            PresserMatches { presser, listing }
        })
        .collect()
}

fn listing_of<'a>(presser: &WaitingPresser, roster: &'a [ListedEnrolee]) -> Listing<'a> {
    let account = AccountIdentity::from(presser);
    let mut is_anyone_similar = false;
    let matches = roster
        .iter()
        .filter_map(|enrolee| {
            let found = similarities(&account, &enrolee.person);
            is_anyone_similar |= !found.is_empty();
            MatchConfidence::of(&found).map(|confidence| LeveledMatch {
                enrolee,
                confidence,
                similarities: found,
            })
        })
        .collect();
    Listing::Listed {
        matches,
        is_anyone_similar,
    }
}

/// The accounts that match each person no account is linked to, at their level. A person already
/// judged likely ignoring for an account stays that account's at every level.
type Claims<'a> = HashMap<&'a str, Vec<(Uuid, MatchConfidence)>>;

fn claims_by_person<'a>(
    matched: &'a [PresserMatches<'a>],
    judged: &'a [LikelyIgnoringPerson],
) -> Claims<'a> {
    let mut claims = Claims::new();
    for presser_matches in matched {
        let Listing::Listed { matches, .. } = &presser_matches.listing else {
            continue;
        };
        for found in matches {
            if found.enrolee.linked_user_id.is_none() {
                claims
                    .entry(found.enrolee.person.person_id.expose_secret())
                    .or_default()
                    .push((presser_matches.presser.user_id, found.confidence));
            }
        }
    }
    for person in judged {
        claims
            .entry(person.sisu_person_id.expose_secret())
            .or_default()
            .push((person.user_id, MatchConfidence::ALL[0]));
    }
    claims
}

/// Every presser's verdict at `min_confidence`.
fn assess<'a>(
    matched: &'a [PresserMatches<'a>],
    claims: &Claims<'_>,
    min_confidence: MatchConfidence,
    mark_not_enrolled: bool,
) -> Vec<Assessed<'a>> {
    use AdminLikelyIgnoringHandCheckReason as Reason;
    matched
        .iter()
        .map(|presser_matches| {
            let presser = presser_matches.presser;
            let verdict = match &presser_matches.listing {
                Listing::NoCourseCode => Verdict::hand_check(Reason::NoCourseCode, None),
                Listing::StudyRegistryUnavailable => {
                    Verdict::hand_check(Reason::StudyRegistryUnavailable, None)
                }
                Listing::Listed {
                    matches,
                    is_anyone_similar,
                } => verdict_of(
                    presser,
                    matches,
                    *is_anyone_similar,
                    min_confidence,
                    mark_not_enrolled,
                    claims,
                ),
            };
            Assessed { presser, verdict }
        })
        .collect()
}

/// A row is matched only when exactly one unlinked person reaches `min_confidence` and no other
/// account claims that person at it.
fn verdict_of<'a>(
    presser: &WaitingPresser,
    matches: &'a [LeveledMatch<'a>],
    is_anyone_similar: bool,
    min_confidence: MatchConfidence,
    mark_not_enrolled: bool,
    claims: &Claims<'_>,
) -> Verdict<'a> {
    use AdminLikelyIgnoringHandCheckReason as Reason;
    let Some(strongest) = matches.iter().min_by_key(|found| found.confidence) else {
        return if is_anyone_similar {
            Verdict::hand_check(Reason::NoConfidentMatch, None)
        } else if mark_not_enrolled {
            Verdict::not_enrolled()
        } else {
            Verdict::hand_check(Reason::NobodySimilar, None)
        };
    };
    let best_level = strongest.confidence;
    if let Some(linked) = matches
        .iter()
        .find(|found| found.confidence == best_level && found.enrolee.linked_user_id.is_some())
    {
        return Verdict::hand_check(Reason::LinkedToAnotherAccount, Some(linked));
    }
    let mut qualifying = matches.iter().filter(|found| {
        found.confidence.meets(min_confidence) && found.enrolee.linked_user_id.is_none()
    });
    let Some(best) = qualifying.next() else {
        return Verdict::hand_check(Reason::BelowChosenLevel, Some(strongest));
    };
    if qualifying.next().is_some() {
        return Verdict::several_possible_people(best_level);
    }
    let is_claimed_by_another_account = claims
        .get(best.enrolee.person.person_id.expose_secret())
        .is_some_and(|claims| {
            claims
                .iter()
                .any(|(user_id, other)| *user_id != presser.user_id && other.meets(min_confidence))
        });
    let group = if is_claimed_by_another_account {
        AdminLikelyIgnoringBatchGroup::SeveralPossible
    } else {
        AdminLikelyIgnoringBatchGroup::Matched
    };
    Verdict::resting_on(group, best)
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route(
        "/likely-ignoring-batch/preview",
        web::post().to(admin_preview_likely_ignoring_batch),
    )
    .route(
        "/likely-ignoring-batch/run",
        web::post().to(admin_run_likely_ignoring_batch),
    );
}
