//! Assignment and Grade Services 2.0.

use chrono::{DateTime, Utc};
use headless_lms_utils::secret_string::serialize_exposed;
use secrecy::SecretString;
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};

use super::datetime;

pub const SCOPE_LINE_ITEM: &str = "https://purl.imsglobal.org/spec/lti-ags/scope/lineitem";
pub const SCOPE_LINE_ITEM_READONLY: &str =
    "https://purl.imsglobal.org/spec/lti-ags/scope/lineitem.readonly";
pub use headless_lms_models::lti::lti_platform_resource_links::SCOPE_SCORE;

pub const LINE_ITEM_MEDIA_TYPE: &str = "application/vnd.ims.lis.v2.lineitem+json";
pub const LINE_ITEM_CONTAINER_MEDIA_TYPE: &str =
    "application/vnd.ims.lis.v2.lineitemcontainer+json";
pub const SCORE_MEDIA_TYPE: &str = "application/vnd.ims.lis.v1.score+json";

/// The AGS `endpoint` claim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgsEndpointClaim {
    /// The scopes the tool may request.
    #[serde(default)]
    pub scope: Vec<String>,
    /// The line item container of the context.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lineitems: Option<String>,
    /// The line item of this link. Absent if it has none or several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lineitem: Option<String>,
}

/// One gradebook column. A container is a plain JSON array of these.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineItem {
    /// The URL of the line item, set by the platform.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub label: String,
    pub score_maximum: f64,
    /// The `id` of the resource link it belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_link_id: Option<String>,
    /// The tool's own id for the graded resource.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(
        default,
        with = "datetime::optional",
        skip_serializing_if = "Option::is_none"
    )]
    pub start_date_time: Option<DateTime<Utc>>,
    #[serde(
        default,
        with = "datetime::optional",
        skip_serializing_if = "Option::is_none"
    )]
    pub end_date_time: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grades_released: Option<bool>,
}

/// Where scores of a line item are posted. Appends to the path and keeps the query, because line item
/// URLs can carry one, such as `?type_id=`.
pub fn scores_url(line_item_url: &str) -> String {
    let (path, query) = match line_item_url.find('?') {
        Some(index) => line_item_url.split_at(index),
        None => (line_item_url, ""),
    };
    format!("{}/scores{query}", path.trim_end_matches('/'))
}

/// The body of a score POST, as we send it. What tools send us is read as a [`ReceivedScore`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Score {
    /// The `sub` of the learner in the receiving platform.
    #[serde(serialize_with = "serialize_exposed")]
    pub user_id: SecretString,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score_given: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score_maximum: Option<f64>,
    pub activity_progress: ActivityProgress,
    pub grading_progress: GradingProgress,
    /// Must increase with every score of the same user and line item. Sent in microseconds, so
    /// smaller steps are lost.
    #[serde(with = "datetime")]
    pub timestamp: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}

/// The body of a score POST from a tool. Read more leniently than [`Score`] is written.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceivedScore {
    /// The `sub` of the learner in our launches.
    pub user_id: SecretString,
    #[serde(default, deserialize_with = "number_or_text")]
    pub score_given: Option<f64>,
    #[serde(default, deserialize_with = "number_or_text")]
    pub score_maximum: Option<f64>,
    pub activity_progress: ActivityProgress,
    pub grading_progress: GradingProgress,
    #[serde(with = "datetime")]
    pub timestamp: DateTime<Utc>,
    #[serde(default)]
    pub comment: Option<String>,
    /// When the learner handed in the work.
    #[serde(
        default,
        rename = "submission",
        deserialize_with = "submitted_at_or_none"
    )]
    pub submitted_at: Option<DateTime<Utc>>,
}

/// The `submittedAt` of a `submission`. An unreadable one must not cost the learner the score.
fn submitted_at_or_none<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<DateTime<Utc>>, D::Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Submission {
        #[serde(with = "datetime")]
        submitted_at: DateTime<Utc>,
    }
    let submission = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value::<Submission>(submission)
        .ok()
        .map(|submission| submission.submitted_at))
}

/// A finite number, or the same as text: some tools send `"85.00000"`.
fn number_or_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum NumberOrText {
        Number(f64),
        Text(String),
    }
    let number = match Option::<NumberOrText>::deserialize(deserializer)? {
        None => return Ok(None),
        Some(NumberOrText::Number(number)) => number,
        Some(NumberOrText::Text(text)) => text.trim().parse().map_err(D::Error::custom)?,
    };
    if !number.is_finite() {
        return Err(D::Error::custom("not a finite number"));
    }
    Ok(Some(number))
}

/// How far the learner is, as the specification names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActivityProgress {
    Initialized,
    Started,
    InProgress,
    Submitted,
    Completed,
}

/// How far the grading is. Platforms may show a score only once it is `FullyGraded`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GradingProgress {
    FullyGraded,
    Pending,
    PendingManual,
    Failed,
    NotReady,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_score_has_the_spec_field_names_and_a_microsecond_timestamp() {
        let score = Score {
            user_id: "3".into(),
            score_given: Some(7.5),
            score_maximum: Some(10.0),
            activity_progress: ActivityProgress::Completed,
            grading_progress: GradingProgress::PendingManual,
            timestamp: "2026-01-02T03:04:05.123456789Z".parse().unwrap(),
            comment: None,
        };
        assert_eq!(
            serde_json::to_value(score).unwrap(),
            json!({
                "userId": "3",
                "scoreGiven": 7.5,
                "scoreMaximum": 10.0,
                "activityProgress": "Completed",
                "gradingProgress": "PendingManual",
                "timestamp": "2026-01-02T03:04:05.123456Z",
            })
        );
    }

    #[test]
    fn a_score_without_a_timestamp_is_refused() {
        let mut body = json!({
            "userId": "3",
            "activityProgress": "Completed",
            "gradingProgress": "FullyGraded",
            "timestamp": "2026-01-02T03:04:05.5+02:00",
        });
        assert!(serde_json::from_value::<Score>(body.clone()).is_ok());
        body["timestamp"] = json!("");
        assert!(serde_json::from_value::<Score>(body.clone()).is_err());
        body.as_object_mut().unwrap().remove("timestamp");
        assert!(serde_json::from_value::<Score>(body).is_err());
    }

    #[test]
    fn a_received_score_may_have_its_numbers_as_text() {
        let read = |given: serde_json::Value| {
            serde_json::from_value::<ReceivedScore>(json!({
                "userId": "3",
                "scoreGiven": given,
                "scoreMaximum": "1e2",
                "activityProgress": "Completed",
                "gradingProgress": "FullyGraded",
                "timestamp": "2026-01-02T03:04:05+0000",
            }))
            .map(|score| (score.score_given, score.score_maximum))
        };
        for (given, expected) in [
            (json!("85.00000"), Some(85.0)),
            (json!(85), Some(85.0)),
            (json!(8.5), Some(8.5)),
            (json!("-1"), Some(-1.0)),
            (json!(null), None),
        ] {
            assert_eq!(read(given).unwrap(), (expected, Some(100.0)));
        }
        for unreadable in ["", "8,5", "NaN", "inf", "1e999", "A"] {
            assert!(read(json!(unreadable)).is_err(), "{unreadable}");
        }
        assert!(read(json!(true)).is_err());
    }

    #[test]
    fn an_unreadable_submission_time_does_not_cost_the_score() {
        let submitted_at = |submission: serde_json::Value| {
            serde_json::from_value::<ReceivedScore>(json!({
                "userId": "3",
                "activityProgress": "Completed",
                "gradingProgress": "FullyGraded",
                "timestamp": "2026-01-02T03:04:05Z",
                "submission": submission,
            }))
            .unwrap()
            .submitted_at
        };
        let time = DateTime::from_timestamp(1_767_319_200, 0);
        let start = "2026-01-02T01:00:00Z";
        for (submission, expected) in [
            (
                json!({ "startedAt": start, "submittedAt": "2026-01-02T04:00:00+0200" }),
                time,
            ),
            (json!({ "startedAt": start }), None),
            (json!({ "submittedAt": "yesterday" }), None),
            (json!({ "submittedAt": null }), None),
            (json!("text"), None),
            (json!(null), None),
        ] {
            assert_eq!(submitted_at(submission), expected);
        }
    }

    #[test]
    fn line_items_tolerate_null_and_blank_values() {
        let item: LineItem = serde_json::from_value(json!({
            "id": "https://lms.example/2/lineitems/1/lineitem?type_id=1",
            "label": "Exam",
            "scoreMaximum": 10,
            "resourceId": null,
            "tag": "",
            "startDateTime": "",
            "endDateTime": "2026-01-02T03:04:05Z",
        }))
        .unwrap();
        assert_eq!(item.score_maximum, 10.0);
        assert_eq!(item.start_date_time, None);
        assert!(item.end_date_time.is_some());
        let json = serde_json::to_value(&item).unwrap();
        assert!(json.get("startDateTime").is_none());
    }

    #[test]
    fn the_scores_url_keeps_the_query() {
        assert_eq!(
            scores_url("https://lms.example/1/lineitem?type_id=1&u=a/b"),
            "https://lms.example/1/lineitem/scores?type_id=1&u=a/b"
        );
        assert_eq!(
            scores_url("https://lms.example/1/lineitem/"),
            "https://lms.example/1/lineitem/scores"
        );
    }
}
