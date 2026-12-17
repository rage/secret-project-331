//! The `sisu-catalog` phase: for each due course code, fetch the Sisu setup around the realisations
//! our students use into the document store, one paced request at a time, then run the checks.
//!
//! Funidata caches Kori's list endpoints for hours and we never bypass that, so a code is checked at
//! most daily. A 429 or 503 ends the run, and the phase skips its ticks until Sisu's wait is over;
//! the daily cap stops background fetching until the next day.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use headless_lms_models::course_module_suotar_configurations::get_config_facts_for_modules_with_course_code;
use headless_lms_models::course_modules::course_code_match_key;
use headless_lms_models::credit_registrations::RegistrationScope;
use headless_lms_models::external_credit_target_codes::get_config_facts_for_enabled_targets;
use headless_lms_models::library::sisu_catalog::checks::{
    ACTIVE_TRACKED_REALISATION_WINDOW, TrackedRealisationFacts, run_checks,
};
use headless_lms_models::library::sisu_catalog::documents::{
    AssessmentItemId, CompletionMethod, CourseUnit, Realisation, RealisationId,
};
use headless_lms_models::library::sisu_catalog::snapshot::{StoredCatalog, build_snapshot};
use headless_lms_models::sisu_api_calls::{
    DAILY_BACKGROUND_CAP, count_background_calls_today, helsinki_today,
};
use headless_lms_models::sisu_catalog_codes::{
    self, CheckedCode, SisuCatalogCheckOutcome, SisuCatalogCode, get_credit_unit_facts,
};
use headless_lms_models::sisu_catalog_documents::{self, SisuDocumentKind, StoredSisuDocument};
use headless_lms_models::sisu_catalog_findings::sync_for_code;
use headless_lms_models::sisu_tracked_realisations::{self, TrackedRealisation};
use headless_lms_utils::services::sisu::kori::{
    KoriClient, KoriError, KoriErrorVariant, SisuCaller, document_id,
};
use serde::de::DeserializeOwned;
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use tokio_util::sync::CancellationToken;

use crate::error::CreditRegistrationResult;
use crate::workflow::Counts;

/// At least this long between two request starts.
const REQUEST_SPACING: Duration = Duration::from_secs(1);
/// One iteration stops starting codes after this long and goes on at the next tick, so a cold start
/// of hundreds of codes never looks like a hung phase.
const ITERATION_BUDGET: Duration = Duration::from_secs(5 * 60);
/// More requests than this for one code means something is odd about it; it is left unchecked.
/// Each of our assessment items takes two, so about ten fit beside the group, batches and products.
const CALLS_PER_CODE: usize = 24;
/// This many failed codes in a row look like Sisu being down rather than the codes being odd.
const MAX_CONSECUTIVE_FAILURES: usize = 5;
/// How long after a 429 or 503 without `Retry-After` the phase waits.
const DEFAULT_BACK_OFF: TimeDelta = TimeDelta::hours(1);
/// How long a code's group and its assessment items are trusted before being fetched again.
const STABLE_REFRESH_AGE: TimeDelta = TimeDelta::days(14);

/// The Helsinki day the cap was last logged as reached, so it is logged once a day.
static CAP_LOGGED_ON: Mutex<Option<NaiveDate>> = Mutex::new(None);
/// Until when Sisu asked this process to stop calling it. Kept off `next_run_at` so the phase keeps
/// ticking and heartbeating through the wait; a restart forgets it and learns it again in one call.
static BACK_OFF_UNTIL: Mutex<Option<DateTime<Utc>>> = Mutex::new(None);

fn back_off_until(until: DateTime<Utc>) {
    *BACK_OFF_UNTIL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(until);
}

/// Whether Sisu's last 429 or 503 still asks this process to wait.
pub(crate) fn is_backing_off(now: DateTime<Utc>) -> bool {
    BACK_OFF_UNTIL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_some_and(|until| until > now)
}

pub(crate) async fn run(
    pool: &PgPool,
    scope: &RegistrationScope,
    kori: &KoriClient,
    test_mode: bool,
    shutdown: Option<&CancellationToken>,
) -> CreditRegistrationResult<Counts> {
    if kori.is_disabled() {
        return Ok(Counts::default());
    }
    let started = Instant::now();
    let mut conn = pool.acquire().await?;
    let codes = scoped_codes(&mut conn, scope).await?;
    sisu_catalog_codes::ensure_rows(&mut conn, &codes).await?;
    let now = Utc::now();
    let mut due: Vec<SisuCatalogCode> = sisu_catalog_codes::get(&mut conn, Some(&codes))
        .await?
        .into_iter()
        .filter(|code| code.is_due(now))
        .collect();
    due.sort_by_key(|code| code.next_check_at(now));
    if due.is_empty() {
        return Ok(Counts::default());
    }

    let today = helsinki_today(&mut conn).await?;
    let mut pacer = Pacer::new(if test_mode {
        Duration::ZERO
    } else {
        REQUEST_SPACING
    });
    let mut checked = 0;
    let mut failed = 0;
    let mut consecutive_failures = 0;
    let mut run_finding = None;
    for code in &due {
        if started.elapsed() > ITERATION_BUDGET || shutdown.is_some_and(|s| s.is_cancelled()) {
            break;
        }
        let calls_left_today =
            DAILY_BACKGROUND_CAP - count_background_calls_today(&mut conn).await?;
        if calls_left_today <= 0 {
            log_cap_reached_once_a_day(today);
            break;
        }
        let call_budget = CALLS_PER_CODE.min(usize::try_from(calls_left_today).unwrap_or(0));
        let attempted_at = Utc::now();
        let mut walk = Walk {
            conn: &mut conn,
            kori,
            pacer: &mut pacer,
            call_budget,
            calls: 0,
            fetched: 0,
            reused: 0,
            now: attempted_at,
            today,
        };
        match walk.check(code).await {
            Ok(()) => {
                checked += 1;
                consecutive_failures = 0;
            }
            Err(WalkError::Kori(error)) if error.variant == KoriErrorVariant::BackOff => {
                let wait = error
                    .retry_after
                    .and_then(|wait| TimeDelta::from_std(wait).ok())
                    .unwrap_or(DEFAULT_BACK_OFF);
                back_off_until(Utc::now() + wait);
                run_finding = Some(format!(
                    "{}; waiting {} minutes before calling it again.",
                    error.message(),
                    wait.num_minutes()
                ));
                break;
            }
            Err(WalkError::Kori(error)) if error.variant == KoriErrorVariant::Disabled => break,
            Err(WalkError::DailyCapReached) => break,
            Err(WalkError::Db(error)) => return Err(error.into()),
            Err(error) => {
                let is_sisu_failure = matches!(error, WalkError::Kori(_));
                sisu_catalog_codes::record_could_not_check(
                    &mut conn,
                    &code.course_code,
                    attempted_at,
                    &error.to_string(),
                )
                .await?;
                failed += 1;
                if is_sisu_failure {
                    consecutive_failures += 1;
                }
                if consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                    run_finding = Some(format!(
                        "{consecutive_failures} course codes in a row could not be checked; the last: {error}"
                    ));
                    break;
                }
            }
        }
    }
    Ok(Counts::processed_with_failures(checked, failed).with_finding(run_finding))
}

/// The module codes and enabled mooc.fi target codes in scope, paused ones included: a module paused
/// for a Sisu problem is exactly the one to keep checking.
async fn scoped_codes(
    conn: &mut PgConnection,
    scope: &RegistrationScope,
) -> CreditRegistrationResult<Vec<String>> {
    let mut codes = BTreeSet::new();
    if scope.external_credit_target_id.is_none() {
        for module in get_config_facts_for_modules_with_course_code(conn, scope.course_id).await? {
            if let Some(code) = module.uh_course_code {
                codes.insert(course_code_match_key(&code));
            }
        }
    }
    if scope.course_id.is_none() {
        for code in
            get_config_facts_for_enabled_targets(conn, scope.external_credit_target_id).await?
        {
            codes.insert(course_code_match_key(&code.uh_course_code));
        }
    }
    codes.remove("");
    Ok(codes.into_iter().collect())
}

fn log_cap_reached_once_a_day(today: NaiveDate) {
    let mut logged_on = CAP_LOGGED_ON
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if *logged_on != Some(today) {
        *logged_on = Some(today);
        error!(
            cap = DAILY_BACKGROUND_CAP,
            "Sisu catalog checks reached the daily request cap; background Sisu fetching stops until tomorrow"
        );
    }
}

/// Spaces request starts at least `spacing` apart.
struct Pacer {
    spacing: Duration,
    last_start: Option<Instant>,
}

impl Pacer {
    fn new(spacing: Duration) -> Self {
        Self {
            spacing,
            last_start: None,
        }
    }

    async fn wait_turn(&mut self) {
        if let Some(last_start) = self.last_start {
            tokio::time::sleep_until((last_start + self.spacing).into()).await;
        }
        self.last_start = Some(Instant::now());
    }
}

#[derive(Debug)]
enum WalkError {
    Kori(KoriError),
    OverBudget,
    DailyCapReached,
    SearchTruncated,
    Unreadable(String),
    Db(headless_lms_models::ModelError),
}

impl std::fmt::Display for WalkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Kori(error) => error.fmt(f),
            Self::OverBudget => write!(
                f,
                "Checking the code needed more than {CALLS_PER_CODE} requests to Sisu"
            ),
            Self::DailyCapReached => f.write_str("The daily Sisu request cap was reached"),
            Self::SearchTruncated => f.write_str(
                "Sisu's course unit search was cut short, so an exact match may be missing",
            ),
            Self::Unreadable(message) => f.write_str(message),
            Self::Db(error) => error.fmt(f),
        }
    }
}

impl From<headless_lms_models::ModelError> for WalkError {
    fn from(error: headless_lms_models::ModelError) -> Self {
        Self::Db(error)
    }
}

impl From<KoriError> for WalkError {
    fn from(error: KoriError) -> Self {
        Self::Kori(error)
    }
}

impl From<sqlx::Error> for WalkError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(error.into())
    }
}

/// One code's check: what it fetched and from where.
struct Walk<'a, 'c> {
    conn: &'c mut PgConnection,
    kori: &'a KoriClient,
    pacer: &'a mut Pacer,
    call_budget: usize,
    calls: usize,
    fetched: i32,
    reused: i32,
    now: DateTime<Utc>,
    /// In Helsinki, where Sisu's dates are.
    today: NaiveDate,
}

const CALLER: SisuCaller = SisuCaller::Background;

impl Walk<'_, '_> {
    /// Waits for the next request slot, if the code may still make one.
    async fn next_call(&mut self) -> Result<(), WalkError> {
        if self.calls >= self.call_budget {
            return Err(if self.call_budget < CALLS_PER_CODE {
                WalkError::DailyCapReached
            } else {
                WalkError::OverBudget
            });
        }
        self.calls += 1;
        self.pacer.wait_turn().await;
        Ok(())
    }

    async fn store(
        &mut self,
        kind: SisuDocumentKind,
        documents: &[Value],
    ) -> Result<Vec<String>, WalkError> {
        let stored: Vec<(&str, Option<&Value>)> = documents
            .iter()
            .filter_map(|document| Some((document_id(document)?, Some(document))))
            .collect();
        self.fetched += i32::try_from(stored.len()).unwrap_or(i32::MAX);
        sisu_catalog_documents::upsert_many(self.conn, kind, &stored, self.now).await?;
        Ok(stored.into_iter().map(|(id, _)| id.to_string()).collect())
    }

    /// Fetches documents by id in one batch call; when Kori refuses the batch for an unknown id,
    /// asks id by id and records the missing ones as not in Sisu.
    async fn fetch_batch(
        &mut self,
        kind: SisuDocumentKind,
        ids: &[String],
    ) -> Result<(), WalkError> {
        if ids.is_empty() {
            return Ok(());
        }
        self.next_call().await?;
        let batch = match kind {
            SisuDocumentKind::AssessmentItem => self.kori.assessment_items(CALLER, ids).await?,
            _ => self.kori.course_unit_realisations(CALLER, ids).await?,
        };
        if let Some(documents) = batch {
            self.store(kind, &documents).await?;
            return Ok(());
        }
        for id in ids {
            self.next_call().await?;
            let found = match kind {
                SisuDocumentKind::AssessmentItem => {
                    self.kori
                        .assessment_items(CALLER, std::slice::from_ref(id))
                        .await?
                }
                _ => {
                    self.kori
                        .course_unit_realisations(CALLER, std::slice::from_ref(id))
                        .await?
                }
            };
            match found.and_then(|documents| documents.into_iter().next()) {
                Some(document) => {
                    self.store(kind, &[document]).await?;
                }
                None => {
                    sisu_catalog_documents::upsert_many(
                        self.conn,
                        kind,
                        &[(id.as_str(), None)],
                        self.now,
                    )
                    .await?;
                }
            }
        }
        Ok(())
    }

    async fn stored(
        &mut self,
        kind: SisuDocumentKind,
        ids: &[String],
    ) -> Result<Vec<StoredSisuDocument>, WalkError> {
        Ok(sisu_catalog_documents::get_many(self.conn, kind, ids).await?)
    }

    async fn check(&mut self, code: &SisuCatalogCode) -> Result<(), WalkError> {
        let course_code = code.course_code.as_str();
        let today = self.today;

        // The code's course unit group.
        let is_group_stale = code
            .group_resolved_at
            .is_none_or(|resolved| self.now - resolved > STABLE_REFRESH_AGE);
        let (group_id, group_count, group_resolved_at) = if is_group_stale {
            self.next_call().await?;
            let search = self.kori.search_course_units(CALLER, course_code).await?;
            if search.truncated {
                return Err(WalkError::SearchTruncated);
            }
            (
                search.group_ids.first().cloned(),
                search.group_ids.len(),
                Some(self.now),
            )
        } else {
            (
                code.course_unit_group_id.clone(),
                usize::try_from(code.course_unit_group_count).unwrap_or(1),
                None,
            )
        };
        let Some(group_id) = group_id else {
            sync_for_code(self.conn, course_code, &[]).await?;
            sisu_catalog_codes::record_checked(
                self.conn,
                course_code,
                self.now,
                &CheckedCode {
                    outcome: SisuCatalogCheckOutcome::NotInSisu,
                    course_unit_group_id: None,
                    course_unit_group_count: 0,
                    group_resolved_at,
                    course_unit_ids: Vec::new(),
                    documents_fetched: self.fetched,
                    documents_reused: self.reused,
                },
            )
            .await?;
            return Ok(());
        };

        // Every version of the group.
        self.next_call().await?;
        let versions = self.kori.course_units_by_group(CALLER, &group_id).await?;
        let mut course_unit_ids = self.store(SisuDocumentKind::CourseUnit, &versions).await?;

        // The realisations our students use: their documents name our assessment items.
        let tracked =
            sisu_tracked_realisations::get_for_codes(self.conn, &[course_code.to_string()]).await?;
        let tracked_ids: Vec<String> = tracked.iter().map(|t| t.realisation_id.clone()).collect();
        let stored_tracked = self
            .stored(SisuDocumentKind::CourseUnitRealisation, &tracked_ids)
            .await?;
        let active_ids = active_tracked_ids(&tracked, &stored_tracked, self.now, today);
        let stored_tracked_ids: HashSet<&str> = stored_tracked
            .iter()
            .map(|stored| stored.sisu_id.as_str())
            .collect();
        let unstored: Vec<String> = active_ids
            .iter()
            .filter(|id| !stored_tracked_ids.contains(id.as_str()))
            .cloned()
            .collect();
        self.fetch_batch(SisuDocumentKind::CourseUnitRealisation, &unstored)
            .await?;
        let mut fetched_realisations: HashSet<String> = unstored.into_iter().collect();
        let our_realisations = self
            .stored(SisuDocumentKind::CourseUnitRealisation, &active_ids)
            .await?;
        let our_items: BTreeSet<String> = our_realisations
            .iter()
            .filter_map(|stored| readable::<Realisation>(stored.document.as_ref()?))
            .flat_map(|realisation| realisation.assessment_item_ids)
            .map(|id| id.0)
            .collect();
        let group_versions: Vec<CourseUnit> = versions.iter().filter_map(readable).collect();

        // Our items, and the other items of the methods they are in, for the credit sums.
        let mut needed_items = our_items.clone();
        for method in group_versions
            .iter()
            .flat_map(|version| &version.completion_methods)
        {
            if holds_any(method, &our_items) {
                needed_items.extend(method.assessment_item_ids.iter().map(|id| id.0.clone()));
            }
        }
        let needed_items: Vec<String> = needed_items.into_iter().collect();
        let stored_items = self
            .stored(SisuDocumentKind::AssessmentItem, &needed_items)
            .await?;
        let fresh_items: HashSet<&str> = stored_items
            .iter()
            .filter(|stored| self.now - stored.fetched_at < STABLE_REFRESH_AGE)
            .map(|stored| stored.sisu_id.as_str())
            .collect();
        let stale_items: Vec<String> = needed_items
            .iter()
            .filter(|id| !fresh_items.contains(id.as_str()))
            .cloned()
            .collect();
        self.reused += i32::try_from(needed_items.len() - stale_items.len()).unwrap_or(0);
        self.fetch_batch(SisuDocumentKind::AssessmentItem, &stale_items)
            .await?;

        // Every realisation of our items: the live ones, gaps and lifecycle changes.
        for item in &our_items {
            self.next_call().await?;
            let realisations = self
                .kori
                .realisations_by_assessment_item(CALLER, item)
                .await?;
            let ids = self
                .store(SisuDocumentKind::CourseUnitRealisation, &realisations)
                .await?;
            sisu_catalog_documents::set_linked_ids(
                self.conn,
                SisuDocumentKind::AssessmentItem,
                item,
                &ids,
                self.now,
            )
            .await?;
            fetched_realisations.extend(ids);
        }
        let unrefreshed: Vec<String> = active_ids
            .iter()
            .filter(|id| !fetched_realisations.contains(*id))
            .cloned()
            .collect();
        self.fetch_batch(SisuDocumentKind::CourseUnitRealisation, &unrefreshed)
            .await?;

        // Versions outside the group that hold one of our items: the ones our versions borrow it
        // from, or other course units that use an item of our own.
        let group_items: HashSet<&str> = group_versions
            .iter()
            .flat_map(|version| &version.completion_methods)
            .flat_map(|method| &method.assessment_item_ids)
            .map(AssessmentItemId::as_str)
            .collect();
        let mut other_course_unit_ids: BTreeSet<String> = BTreeSet::new();
        for item in &our_items {
            self.next_call().await?;
            let holders = self
                .kori
                .course_units_by_assessment_item(CALLER, item)
                .await?;
            let outside_group: Vec<Value> = holders
                .into_iter()
                .filter(|holder| {
                    holder.get("groupId").and_then(Value::as_str) != Some(group_id.as_str())
                })
                .collect();
            let ids = self
                .store(SisuDocumentKind::CourseUnit, &outside_group)
                .await?;
            if group_items.contains(item.as_str()) {
                other_course_unit_ids.extend(ids);
            } else {
                course_unit_ids.extend(ids);
            }
        }
        course_unit_ids.sort();
        course_unit_ids.dedup();
        // Kept out of `course_unit_ids`, which readers take as this code's own versions.
        other_course_unit_ids.retain(|id| course_unit_ids.binary_search(id).is_err());
        let other_course_unit_ids: Vec<String> = other_course_unit_ids.into_iter().collect();

        // Products of the live versions and of ours.
        let mut product_versions: BTreeSet<String> = BTreeSet::new();
        if !our_items.is_empty() {
            for version in self
                .stored(SisuDocumentKind::CourseUnit, &course_unit_ids)
                .await?
            {
                let Some(unit) = version.document.as_ref().and_then(readable::<CourseUnit>) else {
                    continue;
                };
                let holds_ours = unit
                    .completion_methods
                    .iter()
                    .any(|method| holds_any(method, &our_items));
                let is_live = unit
                    .group_id
                    .as_ref()
                    .is_some_and(|id| id.as_str() == group_id)
                    && unit.is_valid_on(today);
                if holds_ours || is_live {
                    product_versions.insert(version.sisu_id);
                }
            }
        }
        for version_id in &product_versions {
            self.next_call().await?;
            let products = self
                .kori
                .open_university_products(CALLER, version_id)
                .await?;
            let ids = self
                .store(SisuDocumentKind::OpenUniversityProduct, &products)
                .await?;
            sisu_catalog_documents::set_linked_ids(
                self.conn,
                SisuDocumentKind::CourseUnit,
                version_id,
                &ids,
                self.now,
            )
            .await?;
        }

        // The checks, over what is now stored.
        let mut documents = self
            .stored(SisuDocumentKind::CourseUnit, &course_unit_ids)
            .await?;
        documents.extend(
            self.stored(SisuDocumentKind::CourseUnit, &other_course_unit_ids)
                .await?,
        );
        for version in &mut documents {
            // A product list from an earlier check may be stale.
            if !product_versions.contains(&version.sisu_id) {
                version.linked_ids = None;
            }
        }
        let product_ids: Vec<String> = documents
            .iter()
            .flat_map(|version| version.linked_ids.iter().flatten().cloned())
            .collect();
        let items = self
            .stored(SisuDocumentKind::AssessmentItem, &needed_items)
            .await?;
        let mut realisation_ids: Vec<String> = items
            .iter()
            .filter(|item| our_items.contains(&item.sisu_id))
            .flat_map(|item| item.linked_ids.iter().flatten().cloned())
            .chain(tracked_ids.iter().cloned())
            .collect();
        realisation_ids.sort();
        realisation_ids.dedup();
        documents.extend(items);
        documents.extend(
            self.stored(SisuDocumentKind::CourseUnitRealisation, &realisation_ids)
                .await?,
        );
        documents.extend(
            self.stored(SisuDocumentKind::OpenUniversityProduct, &product_ids)
                .await?,
        );
        let credit_units = get_credit_unit_facts(self.conn, course_code).await?;
        let snapshot = build_snapshot(StoredCatalog {
            course_code,
            today,
            group_id: Some(&group_id),
            group_count,
            documents: &documents,
            tracked: tracked
                .iter()
                .map(|t| TrackedRealisationFacts {
                    id: RealisationId(t.realisation_id.clone()),
                    is_recently_seen: self.now - t.last_seen_at < ACTIVE_TRACKED_REALISATION_WINDOW,
                })
                .collect(),
            credit_units,
        })
        .map_err(|error| WalkError::Unreadable(error.to_string()))?;
        let findings = run_checks(&snapshot);
        sync_for_code(self.conn, course_code, &findings).await?;
        sisu_catalog_codes::record_checked(
            self.conn,
            course_code,
            self.now,
            &CheckedCode {
                outcome: SisuCatalogCheckOutcome::Checked,
                course_unit_group_id: Some(group_id),
                course_unit_group_count: i32::try_from(group_count).unwrap_or(i32::MAX),
                group_resolved_at,
                course_unit_ids,
                documents_fetched: self.fetched,
                documents_reused: self.reused,
            },
        )
        .await?;
        Ok(())
    }
}

/// Tracked realisations seen lately, or whose stored copy has not ended.
fn active_tracked_ids(
    tracked: &[TrackedRealisation],
    stored: &[StoredSisuDocument],
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Vec<String> {
    let stored_by_id: HashMap<&str, &StoredSisuDocument> = stored
        .iter()
        .map(|stored| (stored.sisu_id.as_str(), stored))
        .collect();
    tracked
        .iter()
        .filter(|t| {
            now - t.last_seen_at < ACTIVE_TRACKED_REALISATION_WINDOW
                || stored_by_id
                    .get(t.realisation_id.as_str())
                    .and_then(|s| readable::<Realisation>(s.document.as_ref()?))
                    .is_some_and(|realisation| !realisation.has_ended_by(today))
        })
        .map(|t| t.realisation_id.clone())
        .collect()
}

/// Skips an unreadable document; `build_snapshot` reports it if it is still unreadable at the end.
fn readable<T: DeserializeOwned>(document: &Value) -> Option<T> {
    T::deserialize(document).ok()
}

fn holds_any(method: &CompletionMethod, items: &BTreeSet<String>) -> bool {
    method
        .assessment_item_ids
        .iter()
        .any(|item| items.contains(item.as_str()))
}
