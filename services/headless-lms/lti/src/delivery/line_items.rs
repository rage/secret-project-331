//! A platform's gradebook columns, which it calls line items: finds out whether the one that a launch named
//! belongs to the launched link.

use chrono::{DateTime, Duration, Utc};
use headless_lms_models::lti::lti_delivery_pauses;
use headless_lms_models::lti::lti_platform_registrations::LtiPlatformRegistration;
use headless_lms_models::lti::lti_platform_resource_links::{
    self, LtiLineItemProblem, LtiPlatformResourceLink,
};
use headless_lms_models::lti::lti_service_calls::LtiPlatformService;
use serde_json::{Map, Value};
use sqlx::{Connection, PgPool};

use super::token_client::{
    FailureCause, PlatformClient, PlatformRequest, RequestContent, RequestError, RequestFailure,
};
use crate::protocol::ags::{LINE_ITEM_MEDIA_TYPE, SCOPE_LINE_ITEM, SCOPE_LINE_ITEM_READONLY};

const MAX_ITEM_BYTES: usize = 64 * 1024;
/// A line item with a problem is checked again after this, slightly sooner than the daily look at a score.
const PROBLEM_RECHECKED_AFTER: Duration = Duration::hours(23);
/// A check without an answer is repeated after this, unless a score has nowhere to go until then.
pub(super) const UNANSWERED_RECHECKED_AFTER: Duration = Duration::hours(1);

/// Where a link's scores go.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub(crate) enum Column {
    Usable {
        url: String,
    },
    /// Found to be the link's just now, and everyone's scores are noted to be looked at again.
    JustConfirmed,
    /// A launch has named one that may not be used.
    Unusable,
    /// No launch has named one.
    Missing,
}

/// The link's line item. One that a launch has named is checked first; until it is found to be the link's,
/// scores go to the one in use. An error means that there is none in use and the check had no answer.
pub(crate) async fn ensure(
    pool: &PgPool,
    client: &PlatformClient,
    registration: &LtiPlatformRegistration,
    link: &LtiPlatformResourceLink,
) -> Result<Column, RequestError> {
    // The platform did not find one that is also named.
    let usable = (link.line_item_url != link.named_line_item_url)
        .then_some(link.line_item_url.as_ref())
        .flatten();
    let in_use = match usable {
        Some(url) => Column::Usable { url: url.clone() },
        None if link.named_line_item_url.is_some() => Column::Unusable,
        None => Column::Missing,
    };
    let Some(named) = &link.named_line_item_url else {
        return Ok(in_use);
    };
    let has_no_verdict = usable.is_none() && link.line_item_problem.is_none();
    if !has_no_verdict && !is_check_due(link, Utc::now()) {
        return Ok(in_use);
    }
    let problem = match check(client, registration, link, named).await {
        Ok(problem) => problem,
        Err(error @ (RequestError::Postponed { .. } | RequestError::Internal(_))) => {
            return Err(error);
        }
        Err(error @ (RequestError::Failed(_) | RequestError::NotOnPlatform)) => {
            let mut conn = pool.acquire().await?;
            lti_platform_resource_links::record_line_item_check(&mut conn, link.id, named, None)
                .await?;
            return if usable.is_none() {
                Err(error)
            } else {
                Ok(in_use)
            };
        }
    };
    tracing::info!(resource_link_id = %link.id, "Checked an LTI line item: {problem:?}");
    let mut conn = pool.acquire().await?;
    if let Some(found) = problem {
        lti_platform_resource_links::record_line_item_check(&mut conn, link.id, named, problem)
            .await?;
        if is_answer(found) {
            lti_delivery_pauses::end(&mut conn, registration.id, None).await?;
        }
        return Ok(in_use);
    }
    let mut tx = conn.begin().await?;
    let is_new = lti_platform_resource_links::confirm_line_item(&mut tx, link.id, named).await?;
    if is_new {
        lti_delivery_pauses::end(&mut tx, registration.id, Some(link.id)).await?;
    }
    tx.commit().await?;
    Ok(if is_new {
        Column::JustConfirmed
    } else {
        Column::Usable { url: named.clone() }
    })
}

/// Whether the platform said so, which shows that it works. The others are found without asking it.
fn is_answer(problem: LtiLineItemProblem) -> bool {
    match problem {
        LtiLineItemProblem::AnotherLink
        | LtiLineItemProblem::NoOwner
        | LtiLineItemProblem::Gone => true,
        LtiLineItemProblem::NoScope | LtiLineItemProblem::AnotherSite => false,
    }
}

/// Whether a launch has named a line item that is unchecked, or was checked long enough ago.
pub(super) fn is_check_due(link: &LtiPlatformResourceLink, now: DateTime<Utc>) -> bool {
    if link.named_line_item_url.is_none() {
        return false;
    }
    let Some(checked_at) = link.line_item_checked_at else {
        return true;
    };
    let wait = match link.line_item_problem {
        Some(_) => PROBLEM_RECHECKED_AFTER,
        None => UNANSWERED_RECHECKED_AFTER,
    };
    now >= checked_at + wait
}

/// `None` if the line item is the link's.
async fn check(
    client: &PlatformClient,
    registration: &LtiPlatformRegistration,
    link: &LtiPlatformResourceLink,
    url: &str,
) -> Result<Option<LtiLineItemProblem>, RequestError> {
    if client.url_on_platform(registration, url).is_none() {
        return Ok(Some(LtiLineItemProblem::AnotherSite));
    }
    let Some(scope) = read_scope(&link.ags_scopes) else {
        return Ok(Some(LtiLineItemProblem::NoScope));
    };
    let request = PlatformRequest {
        service: LtiPlatformService::LineItems,
        score_id: None,
        content: RequestContent::Get {
            accept: LINE_ITEM_MEDIA_TYPE,
        },
        max_response_bytes: MAX_ITEM_BYTES,
        body_problem: |body| parse_item(body).err(),
    };
    let body = match client
        .send_authorized(registration, &[scope], url, request)
        .await
    {
        Ok(body) => body,
        Err(RequestError::Failed(RequestFailure {
            cause: FailureCause::NotFound,
            ..
        })) => return Ok(Some(LtiLineItemProblem::Gone)),
        Err(error) => return Err(error),
    };
    // The platform works, and a later attempt may go better.
    let item = parse_item(&body).map_err(|message| {
        RequestError::Failed(RequestFailure {
            cause: FailureCause::Request,
            message,
            http_status: Some(200),
        })
    })?;
    let owner = match item.get("resourceLinkId") {
        Some(Value::String(id)) if !id.is_empty() => id.clone(),
        Some(Value::Number(id)) => id.to_string(),
        None
        | Some(
            Value::Null | Value::Bool(_) | Value::String(_) | Value::Array(_) | Value::Object(_),
        ) => return Ok(Some(LtiLineItemProblem::NoOwner)),
    };
    Ok((owner != link.resource_link_id).then_some(LtiLineItemProblem::AnotherLink))
}

fn parse_item(body: &[u8]) -> Result<Map<String, Value>, String> {
    serde_json::from_slice(body).map_err(|_| "The platform's answer is not a line item".to_string())
}

/// The weakest offered scope that lets the platform's line items be read.
pub(super) fn read_scope(offered: &[String]) -> Option<&'static str> {
    [SCOPE_LINE_ITEM_READONLY, SCOPE_LINE_ITEM]
        .into_iter()
        .find(|scope| offered.iter().any(|offered| offered == scope))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weakest_offered_scope_reads_line_items() {
        let offered = |scopes: &[&str]| {
            let scopes: Vec<String> = scopes.iter().map(|scope| scope.to_string()).collect();
            read_scope(&scopes)
        };
        assert_eq!(offered(&[]), None);
        assert_eq!(offered(&["score"]), None);
        assert_eq!(offered(&[SCOPE_LINE_ITEM]), Some(SCOPE_LINE_ITEM));
        assert_eq!(
            offered(&[SCOPE_LINE_ITEM, SCOPE_LINE_ITEM_READONLY]),
            Some(SCOPE_LINE_ITEM_READONLY)
        );
    }
}
