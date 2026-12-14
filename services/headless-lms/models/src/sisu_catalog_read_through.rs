//! Sisu catalog documents for people waiting on an answer: a stored copy at most
//! [`READ_THROUGH_MAX_AGE`] old, otherwise one live Kori fetch that is then stored. When the fetch
//! fails, or Sisu calls are switched off, an older copy is the answer.

use std::sync::Arc;
use std::time::{Duration, Instant};

use headless_lms_base::error::backend_error::BackendError;
use headless_lms_utils::error::util_error::{
    SisuErrorVariant, UtilError, UtilErrorType, UtilResult,
};
use headless_lms_utils::services::sisu::SisuDocuments;
use headless_lms_utils::services::sisu::kori::{
    BufferedSisuCallLog, KoriClient, KoriError, SisuCaller, document_id,
};
use serde_json::Value;

use crate::course_modules::course_code_match_key;
use crate::prelude::*;
use crate::sisu_api_calls::{self, NewSisuApiCall};
use crate::sisu_catalog_codes;
use crate::sisu_catalog_documents::{
    self, READ_THROUGH_MAX_AGE, SisuDocumentKind, StoredSisuDocument,
};

/// Reads through the document store on one connection. Live fetches stop once `budget` from
/// creation has passed; after that only stored copies answer.
pub struct SisuReadThrough<'c> {
    conn: &'c mut PgConnection,
    kori: KoriClient,
    log: Arc<BufferedSisuCallLog>,
    caller: SisuCaller,
    deadline: Instant,
}

impl<'c> SisuReadThrough<'c> {
    pub fn new(
        conn: &'c mut PgConnection,
        app_base_url: &str,
        caller: SisuCaller,
        budget: Duration,
    ) -> Self {
        let log = Arc::new(BufferedSisuCallLog::default());
        Self {
            conn,
            kori: KoriClient::new(app_base_url, log.clone()).with_request_timeout(budget),
            log,
            caller,
            deadline: Instant::now() + budget,
        }
    }

    fn may_fetch(&self) -> bool {
        !self.kori.is_disabled() && Instant::now() < self.deadline
    }

    async fn flush_calls(&mut self) {
        for call in self.log.take() {
            if let Err(error) = sisu_api_calls::insert(self.conn, &NewSisuApiCall::from(call)).await
            {
                error!("Could not insert a sisu_api_calls row: {error}");
            }
        }
    }

    /// Runs one live fetch and logs it, or answers `None` when no fetch may start.
    async fn fetch<T>(
        &mut self,
        fetch: impl AsyncFnOnce(&KoriClient, SisuCaller) -> Result<T, KoriError>,
    ) -> Option<Result<T, KoriError>> {
        if !self.may_fetch() {
            return None;
        }
        let result = fetch(&self.kori, self.caller).await;
        self.flush_calls().await;
        Some(result)
    }

    /// One document by id, through the store; `fetch` asks Kori for it.
    async fn document(
        &mut self,
        kind: SisuDocumentKind,
        id: &str,
        fetch: impl AsyncFnOnce(&KoriClient, SisuCaller) -> Result<Option<Value>, KoriError>,
    ) -> UtilResult<Option<Value>> {
        let now = Utc::now();
        let stored = sisu_catalog_documents::get(self.conn, kind, id)
            .await
            .map_err(store_error)?;
        if let Some(stored) = &stored
            && stored.is_younger_than(READ_THROUGH_MAX_AGE, now)
        {
            return Ok(stored.document.clone());
        }
        let fetched = self.fetch(fetch).await;
        match fetched {
            Some(Ok(document)) => {
                sisu_catalog_documents::upsert_many(
                    self.conn,
                    kind,
                    &[(id.to_string(), document.clone())],
                    now,
                )
                .await
                .map_err(store_error)?;
                Ok(document)
            }
            failure => stale_or_error(stored.map(|stored| stored.document), failure),
        }
    }

    async fn store_all(
        &mut self,
        kind: SisuDocumentKind,
        documents: &[Value],
    ) -> UtilResult<Vec<String>> {
        let rows: Vec<(String, Option<Value>)> = documents
            .iter()
            .filter_map(|document| {
                Some((document_id(document)?.to_string(), Some(document.clone())))
            })
            .collect();
        sisu_catalog_documents::upsert_many(self.conn, kind, &rows, Utc::now())
            .await
            .map_err(store_error)?;
        Ok(rows.into_iter().map(|(id, _)| id).collect())
    }

    async fn stored_documents(
        &mut self,
        kind: SisuDocumentKind,
        ids: &[String],
    ) -> UtilResult<Vec<StoredSisuDocument>> {
        sisu_catalog_documents::get_many(self.conn, kind, ids)
            .await
            .map_err(store_error)
    }

    async fn live_versions(&mut self, course_code: &str) -> Option<Result<Vec<Value>, KoriError>> {
        let search = match self
            .fetch(async |kori, caller| kori.search_course_units(caller, course_code).await)
            .await?
        {
            Ok(search) => search,
            Err(error) => return Some(Err(error)),
        };
        let mut versions = Vec::new();
        for group_id in &search.group_ids {
            match self
                .fetch(async |kori, caller| kori.course_units_by_group(caller, group_id).await)
                .await?
            {
                Ok(group_versions) => versions.extend(group_versions),
                Err(error) => return Some(Err(error)),
            }
        }
        let stored = async {
            let ids = self
                .store_all(SisuDocumentKind::CourseUnit, &versions)
                .await?;
            sisu_catalog_codes::record_group(self.conn, course_code, &search.group_ids, &ids)
                .await
                .map_err(store_error)
        }
        .await;
        if let Err(error) = stored {
            error!("Could not store Sisu course unit versions: {error}");
        }
        Some(Ok(versions))
    }
}

#[async_trait::async_trait]
impl SisuDocuments for SisuReadThrough<'_> {
    async fn course_unit_versions(&mut self, course_code: &str) -> UtilResult<Vec<Value>> {
        let key = course_code_match_key(course_code);
        let now = Utc::now();
        let code = sisu_catalog_codes::get(self.conn, Some(std::slice::from_ref(&key)))
            .await
            .map_err(store_error)?
            .into_iter()
            .next();
        let version_ids = code
            .as_ref()
            .map(|code| code.course_unit_ids.clone())
            .unwrap_or_default();
        let stored_versions = self
            .stored_documents(SisuDocumentKind::CourseUnit, &version_ids)
            .await?;
        let is_fresh = code.as_ref().is_some_and(|code| {
            code.group_resolved_at
                .is_some_and(|resolved| now - resolved < READ_THROUGH_MAX_AGE)
        }) && stored_versions.len() == version_ids.len()
            && stored_versions
                .iter()
                .all(|version| version.is_younger_than(READ_THROUGH_MAX_AGE, now));
        let stored: Vec<Value> = stored_versions
            .into_iter()
            .filter_map(|version| version.document)
            .filter(|document| has_code(document, &key))
            .collect();
        if is_fresh {
            return Ok(stored);
        }
        let live = self.live_versions(&key).await;
        match live {
            Some(Ok(versions)) => Ok(versions
                .into_iter()
                .filter(|document| has_code(document, &key))
                .collect()),
            failure => stale_or_error((!stored.is_empty()).then_some(Some(stored)), failure)
                .map(Option::unwrap_or_default),
        }
    }

    async fn realisations_by_assessment_item(
        &mut self,
        assessment_item_id: &str,
    ) -> UtilResult<Vec<Value>> {
        let now = Utc::now();
        let item = sisu_catalog_documents::get(
            self.conn,
            SisuDocumentKind::AssessmentItem,
            assessment_item_id,
        )
        .await
        .map_err(store_error)?;
        let linked = item
            .as_ref()
            .and_then(|item| Some((item.linked_ids.clone()?, item.linked_ids_fetched_at?)));
        let stored = match &linked {
            Some((ids, _)) => Some(
                self.stored_documents(SisuDocumentKind::CourseUnitRealisation, ids)
                    .await?
                    .into_iter()
                    .filter_map(|realisation| realisation.document)
                    .collect::<Vec<_>>(),
            ),
            None => None,
        };
        if let (Some(stored), Some((_, fetched_at))) = (&stored, &linked)
            && now - *fetched_at < READ_THROUGH_MAX_AGE
        {
            return Ok(stored.clone());
        }
        let fetched = self
            .fetch(async |kori, caller| {
                kori.realisations_by_assessment_item(caller, assessment_item_id)
                    .await
            })
            .await;
        match fetched {
            Some(Ok(realisations)) => {
                let ids = self
                    .store_all(SisuDocumentKind::CourseUnitRealisation, &realisations)
                    .await?;
                // Without a stored item there is no row to hang the list on; the next read asks
                // Kori again.
                if item.is_some() {
                    sisu_catalog_documents::set_linked_ids(
                        self.conn,
                        SisuDocumentKind::AssessmentItem,
                        assessment_item_id,
                        &ids,
                        now,
                    )
                    .await
                    .map_err(store_error)?;
                }
                Ok(realisations)
            }
            failure => stale_or_error(stored.map(Some), failure).map(Option::unwrap_or_default),
        }
    }

    async fn person(&mut self, person_id: &str) -> UtilResult<Option<Value>> {
        self.document(SisuDocumentKind::Person, person_id, async |kori, caller| {
            kori.person(caller, person_id).await
        })
        .await
    }

    async fn organisation(&mut self, organisation_id: &str) -> UtilResult<Option<Value>> {
        self.document(
            SisuDocumentKind::Organisation,
            organisation_id,
            async |kori, caller| kori.organisation(caller, organisation_id).await,
        )
        .await
    }
}

fn has_code(document: &Value, key: &str) -> bool {
    document
        .get("code")
        .and_then(Value::as_str)
        .is_some_and(|code| course_code_match_key(code) == key)
}

/// The older copy when there is one, else why there is no answer.
fn stale_or_error<T, U>(stale: Option<T>, failure: Option<Result<U, KoriError>>) -> UtilResult<T> {
    if let Some(stale) = stale {
        return Ok(stale);
    }
    Err(match failure {
        Some(Err(error)) => sisu_error(error.message().to_string(), Some(error.into())),
        _ => sisu_error(
            "Sisu could not be asked in time, and nothing about this is stored yet",
            None,
        ),
    })
}

fn store_error(error: ModelError) -> UtilError {
    sisu_error(
        "Reading the stored Sisu documents failed",
        Some(error.into()),
    )
}

#[track_caller]
fn sisu_error(message: impl Into<String>, source: Option<anyhow::Error>) -> UtilError {
    UtilError::new(
        UtilErrorType::SisuClientError(SisuErrorVariant::GenericSisuError),
        message,
        source,
    )
}
