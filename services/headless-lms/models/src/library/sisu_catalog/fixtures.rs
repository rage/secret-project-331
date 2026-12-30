//! Made-up Kori documents shaped like real ones, for the mock Sisu endpoints, the seed and the
//! checks' tests. No code, name, id or person in them is real. `MOCK100` is healthy, each of
//! `MOCK101`–`MOCK110` breaks one confirmed check, [`SHARED_ITEM_CODE`] shares its assessment item
//! with another course unit, and `TEST001`–`TEST003` serve the course description and chatbot
//! contact tests.

use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;

use crate::sisu_catalog_documents::{SisuDocumentKind, StoredSisuDocument};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FixtureCode {
    pub course_code: String,
    /// What the code is broken by, for people reading the mock data.
    pub description: String,
    pub group_id: String,
    pub course_units: Vec<Value>,
    pub assessment_items: Vec<Value>,
    pub realisations: Vec<Value>,
    pub products: Vec<Value>,
    /// The realisations our mock students are enrolled on.
    pub tracked_realisation_ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FixtureWorld {
    pub codes: Vec<FixtureCode>,
    pub persons: Vec<Value>,
    pub organisations: Vec<Value>,
}

pub static FIXTURES: LazyLock<FixtureWorld> = LazyLock::new(|| {
    serde_json::from_str(include_str!("fixtures/kori.json")).expect("Kori fixtures parse")
});

/// The healthy code.
pub const HEALTHY_CODE: &str = "MOCK100";
/// A healthy code whose assessment item [`SHARED_ITEM_OTHER_CODE`]'s degree method also uses,
/// together with an item of its own.
pub const SHARED_ITEM_CODE: &str = "MOCK111";
pub const SHARED_ITEM_OTHER_CODE: &str = "MOCK211";

impl FixtureWorld {
    pub fn code(&self, course_code: &str) -> Option<&FixtureCode> {
        self.codes
            .iter()
            .find(|code| code.course_code.eq_ignore_ascii_case(course_code.trim()))
    }

    fn all_documents(&self) -> impl Iterator<Item = &Value> {
        self.codes.iter().flat_map(|code| {
            code.course_units
                .iter()
                .chain(&code.assessment_items)
                .chain(&code.realisations)
                .chain(&code.products)
        })
    }

    pub fn course_units(&self) -> impl Iterator<Item = &Value> {
        self.codes.iter().flat_map(|code| code.course_units.iter())
    }

    pub fn assessment_items(&self) -> impl Iterator<Item = &Value> {
        self.codes
            .iter()
            .flat_map(|code| code.assessment_items.iter())
    }

    pub fn realisations(&self) -> impl Iterator<Item = &Value> {
        self.codes.iter().flat_map(|code| code.realisations.iter())
    }

    pub fn products(&self) -> impl Iterator<Item = &Value> {
        self.codes.iter().flat_map(|code| code.products.iter())
    }

    /// Any document with this id.
    pub fn document(&self, id: &str) -> Option<&Value> {
        self.all_documents()
            .chain(&self.persons)
            .chain(&self.organisations)
            .find(|document| document.get("id").and_then(Value::as_str) == Some(id))
    }
}

impl FixtureCode {
    /// The code's documents as a complete check would have stored them, with each item's
    /// realisations and each version's products linked.
    pub fn stored_documents(&self, fetched_at: DateTime<Utc>) -> Vec<StoredSisuDocument> {
        let stored = |kind, document: &Value, linked_ids: Option<Vec<String>>| StoredSisuDocument {
            kind,
            sisu_id: id_of(document).to_string(),
            document: Some(document.clone()),
            fetched_at,
            linked_ids_fetched_at: linked_ids.as_ref().map(|_| fetched_at),
            linked_ids,
        };
        let units = self.course_units.iter().map(|unit| {
            let products = self
                .products
                .iter()
                .filter(|product| product.get("courseUnitId") == unit.get("id"))
                .map(|product| id_of(product).to_string())
                .collect();
            stored(SisuDocumentKind::CourseUnit, unit, Some(products))
        });
        let items = self.assessment_items.iter().map(|item| {
            let realisations = self
                .realisations
                .iter()
                .filter(|realisation| {
                    realisation
                        .get("assessmentItemIds")
                        .and_then(Value::as_array)
                        .is_some_and(|ids| ids.contains(&Value::String(id_of(item).to_string())))
                })
                .map(|realisation| id_of(realisation).to_string())
                .collect();
            stored(SisuDocumentKind::AssessmentItem, item, Some(realisations))
        });
        let realisations = self
            .realisations
            .iter()
            .map(|realisation| stored(SisuDocumentKind::CourseUnitRealisation, realisation, None));
        let products = self
            .products
            .iter()
            .map(|product| stored(SisuDocumentKind::OpenUniversityProduct, product, None));
        units
            .chain(items)
            .chain(realisations)
            .chain(products)
            .collect()
    }
}

fn id_of(document: &Value) -> &str {
    document
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
}
