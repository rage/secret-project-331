//! Reads one code's stored documents into the typed [`CatalogSnapshot`] the checks take.

use std::collections::HashMap;

use chrono::NaiveDate;

use super::checks::{CatalogSnapshot, CreditUnitFacts, TrackedRealisationFacts};
use super::documents::{
    AssessmentItemId, CourseUnit, CourseUnitGroupId, Product, RealisationId, UnreadableDocument,
    parse,
};
use crate::sisu_catalog_documents::{SisuDocumentKind, StoredSisuDocument};

/// The stored documents of one code, any kind and order.
pub struct StoredCatalog<'a> {
    pub course_code: &'a str,
    pub today: NaiveDate,
    pub group_id: Option<&'a str>,
    pub group_count: usize,
    pub documents: &'a [StoredSisuDocument],
    pub tracked: Vec<TrackedRealisationFacts>,
    pub credit_units: Vec<CreditUnitFacts>,
}

pub fn build_snapshot(stored: StoredCatalog<'_>) -> Result<CatalogSnapshot, UnreadableDocument> {
    let mut course_units: Vec<CourseUnit> = Vec::new();
    let mut assessment_items = HashMap::new();
    let mut realisations = HashMap::new();
    let mut realisations_by_item = HashMap::new();
    let mut products_by_id: HashMap<&str, Product> = HashMap::new();
    let mut product_ids: Vec<&str> = Vec::new();
    for stored_document in stored.documents {
        let id = stored_document.sisu_id.as_str();
        let document = stored_document.document.as_ref();
        match stored_document.kind {
            SisuDocumentKind::CourseUnit => {
                if let Some(document) = document {
                    course_units.push(parse("course unit", id, document)?);
                }
                product_ids.extend(
                    stored_document
                        .linked_ids
                        .iter()
                        .flatten()
                        .map(String::as_str),
                );
            }
            SisuDocumentKind::AssessmentItem => {
                let item = document
                    .map(|document| parse("assessment item", id, document))
                    .transpose()?;
                if let Some(linked) = &stored_document.linked_ids {
                    realisations_by_item.insert(
                        AssessmentItemId(id.to_string()),
                        linked.iter().cloned().map(RealisationId).collect(),
                    );
                }
                assessment_items.insert(AssessmentItemId(id.to_string()), item);
            }
            SisuDocumentKind::CourseUnitRealisation => {
                let realisation = document
                    .map(|document| parse("realisation", id, document))
                    .transpose()?;
                realisations.insert(RealisationId(id.to_string()), realisation);
            }
            SisuDocumentKind::OpenUniversityProduct => {
                if let Some(document) = document {
                    products_by_id.insert(id, parse("open university product", id, document)?);
                }
            }
            SisuDocumentKind::Person | SisuDocumentKind::Organisation => {}
        }
    }
    let group_items: Vec<AssessmentItemId> = course_units
        .iter()
        .filter(|unit| is_in_group(unit, stored.group_id))
        .flat_map(|unit| &unit.completion_methods)
        .flat_map(|method| method.assessment_item_ids.iter().cloned())
        .collect();
    let (other_course_units, course_units): (Vec<CourseUnit>, Vec<CourseUnit>) =
        course_units.into_iter().partition(|unit| {
            !is_in_group(unit, stored.group_id)
                && group_items.iter().any(|item| unit.contains(item))
        });
    let mut products = Vec::new();
    for id in product_ids {
        if let Some(product) = products_by_id.remove(id) {
            products.push(product);
        }
    }
    Ok(CatalogSnapshot {
        course_code: stored.course_code.to_string(),
        today: stored.today,
        group_id: stored.group_id.map(|id| CourseUnitGroupId(id.to_string())),
        group_count: stored.group_count,
        course_units,
        other_course_units,
        assessment_items,
        realisations,
        realisations_by_item,
        products,
        tracked: stored.tracked,
        credit_units: stored.credit_units,
    })
}

fn is_in_group(unit: &CourseUnit, group_id: Option<&str>) -> bool {
    unit.group_id
        .as_ref()
        .is_some_and(|id| Some(id.as_str()) == group_id)
}
