//! Reads one code's stored documents into the typed [`CatalogSnapshot`] the checks take.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;

use super::checks::{CatalogSnapshot, CreditUnitFacts, TrackedRealisationFacts};
use super::documents::{
    AssessmentItemId, CourseUnit, CourseUnitGroupId, Product, Realisation, RealisationId,
    UnreadableDocument, parse,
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
    let group_id = stored.group_id.map(|id| CourseUnitGroupId(id.to_string()));
    let group_items: HashSet<AssessmentItemId> = course_units
        .iter()
        .filter(|unit| unit.is_in_group(group_id.as_ref()))
        .flat_map(|unit| &unit.completion_methods)
        .flat_map(|method| method.assessment_item_ids.iter().cloned())
        .collect();
    // Items our realisations use that no group version holds: their holders are the units we
    // borrow from, which stay among `course_units` even when they also use a group item.
    let borrowed_items: HashSet<&AssessmentItemId> = stored
        .tracked
        .iter()
        .filter_map(|tracked| {
            let realisation: &Realisation = realisations.get(&tracked.id)?.as_ref()?;
            // As in `CatalogSnapshot::active_tracked`.
            (tracked.is_recently_seen || !realisation.has_ended_by(stored.today))
                .then_some(realisation)
        })
        .flat_map(|realisation| &realisation.assessment_item_ids)
        .filter(|item| !group_items.contains(*item))
        .collect();
    let mut other_course_units = Vec::new();
    course_units.retain(|unit| {
        if unit.is_in_group(group_id.as_ref())
            || !group_items.iter().any(|item| unit.contains(item))
        {
            return true;
        }
        other_course_units.push(unit.clone());
        borrowed_items.iter().any(|item| unit.contains(item))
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
        group_id,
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
