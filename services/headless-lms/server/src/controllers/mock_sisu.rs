//! Sisu's public Kori API, served from the made-up catalog in
//! [`headless_lms_models::library::sisu_catalog::fixtures`]. Behaves like the real endpoints where
//! our code depends on it: the code search is a prefix match, and a batch with one unknown id is a
//! 404 for the whole batch.

use headless_lms_models::library::sisu_catalog::fixtures::FIXTURES;
use serde_json::{Value, json};

use crate::prelude::*;

fn assert_mock_sisu(app_conf: &ApplicationConfiguration) {
    assert!(app_conf.test_mode && app_conf.test_sisu);
}

/// The values of a repeated query parameter, which `web::Query` cannot collect.
fn query_values(request: &HttpRequest, key: &str) -> Vec<String> {
    url::form_urlencoded::parse(request.query_string().as_bytes())
        .filter(|(name, _)| name == key)
        .map(|(_, value)| value.into_owned())
        .collect()
}

fn id_of(document: &Value) -> Option<&str> {
    document.get("id").and_then(Value::as_str)
}

fn has_item(document: &Value, item_id: &str) -> bool {
    let in_list = |list: Option<&Value>| {
        list.and_then(Value::as_array)
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(item_id)))
    };
    in_list(document.get("assessmentItemIds"))
        || document
            .get("completionMethods")
            .and_then(Value::as_array)
            .is_some_and(|methods| {
                methods
                    .iter()
                    .any(|method| in_list(method.get("assessmentItemIds")))
            })
}

async fn course_unit_search(
    request: HttpRequest,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    assert_mock_sisu(&app_conf);
    let token = skip_authorize();
    let query = query_values(&request, "codeQuery")
        .into_iter()
        .next()
        .unwrap_or_default()
        .to_uppercase();
    let search_results: Vec<Value> = FIXTURES
        .course_units()
        .filter(|unit| {
            unit.get("code")
                .and_then(Value::as_str)
                .is_some_and(|code| code.to_uppercase().starts_with(&query))
        })
        .map(|unit| {
            json!({
                "id": unit.get("id"),
                "code": unit.get("code"),
                "groupId": unit.get("groupId"),
                "name": unit.get("name"),
            })
        })
        .collect();
    token.authorized_ok(HttpResponse::Ok().json(json!({
        "searchResults": search_results,
        "truncated": false,
    })))
}

async fn course_units(
    request: HttpRequest,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    assert_mock_sisu(&app_conf);
    let token = skip_authorize();
    let group_ids = query_values(&request, "groupId");
    let item_ids = query_values(&request, "assessmentItemId");
    let units: Vec<&Value> = FIXTURES
        .course_units()
        .filter(|unit| {
            unit.get("groupId")
                .and_then(Value::as_str)
                .is_some_and(|group| group_ids.iter().any(|id| id == group))
                || item_ids.iter().any(|item| has_item(unit, item))
        })
        .collect();
    token.authorized_ok(HttpResponse::Ok().json(units))
}

fn one_document<'a>(mut documents: impl Iterator<Item = &'a Value>, id: &str) -> HttpResponse {
    match documents.find(|document| id_of(document) == Some(id)) {
        Some(document) => HttpResponse::Ok().json(document),
        None => HttpResponse::NotFound().finish(),
    }
}

/// All the ids, or a 404 for the whole batch when one is unknown, as Kori does.
fn batch<'a>(documents: impl Iterator<Item = &'a Value>, ids: &[String]) -> HttpResponse {
    let documents: Vec<&Value> = documents.collect();
    let mut found = Vec::new();
    for id in ids {
        match documents
            .iter()
            .find(|document| id_of(document) == Some(id.as_str()))
        {
            Some(document) => found.push(document),
            None => return HttpResponse::NotFound().finish(),
        }
    }
    HttpResponse::Ok().json(found)
}

async fn course_unit(
    app_conf: web::Data<ApplicationConfiguration>,
    id: web::Path<String>,
) -> ControllerResult<HttpResponse> {
    assert_mock_sisu(&app_conf);
    let token = skip_authorize();
    token.authorized_ok(one_document(FIXTURES.course_units(), &id))
}

async fn assessment_items(
    request: HttpRequest,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    assert_mock_sisu(&app_conf);
    let token = skip_authorize();
    token.authorized_ok(batch(
        FIXTURES.assessment_items(),
        &query_values(&request, "id"),
    ))
}

async fn course_unit_realisations(
    request: HttpRequest,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    assert_mock_sisu(&app_conf);
    let token = skip_authorize();
    token.authorized_ok(batch(
        FIXTURES.realisations(),
        &query_values(&request, "id"),
    ))
}

async fn realisations_by_assessment_item(
    request: HttpRequest,
    app_conf: web::Data<ApplicationConfiguration>,
) -> ControllerResult<HttpResponse> {
    assert_mock_sisu(&app_conf);
    let token = skip_authorize();
    let item_ids = query_values(&request, "assessmentItemId");
    let realisations: Vec<&Value> = FIXTURES
        .realisations()
        .filter(|realisation| item_ids.iter().any(|item| has_item(realisation, item)))
        .collect();
    token.authorized_ok(HttpResponse::Ok().json(realisations))
}

async fn products_by_course_unit(
    app_conf: web::Data<ApplicationConfiguration>,
    id: web::Path<String>,
) -> ControllerResult<HttpResponse> {
    assert_mock_sisu(&app_conf);
    let token = skip_authorize();
    let products: Vec<&Value> = FIXTURES
        .products()
        .filter(|product| product.get("courseUnitId").and_then(Value::as_str) == Some(id.as_str()))
        .collect();
    token.authorized_ok(HttpResponse::Ok().json(products))
}

async fn person(
    app_conf: web::Data<ApplicationConfiguration>,
    id: web::Path<String>,
) -> ControllerResult<HttpResponse> {
    assert_mock_sisu(&app_conf);
    let token = skip_authorize();
    token.authorized_ok(one_document(FIXTURES.persons.iter(), &id))
}

async fn organisation(
    app_conf: web::Data<ApplicationConfiguration>,
    id: web::Path<String>,
) -> ControllerResult<HttpResponse> {
    assert_mock_sisu(&app_conf);
    let token = skip_authorize();
    token.authorized_ok(one_document(FIXTURES.organisations.iter(), &id))
}

pub fn _add_routes(cfg: &mut ServiceConfig) {
    cfg.route("course-unit-search", web::get().to(course_unit_search))
        .route("course-units", web::get().to(course_units))
        .route("course-units/v1/{id}", web::get().to(course_unit))
        .route("assessment-items", web::get().to(assessment_items))
        .route(
            "course-unit-realisations",
            web::get().to(course_unit_realisations),
        )
        .route(
            "course-unit-realisations-by-assessment-item-id",
            web::get().to(realisations_by_assessment_item),
        )
        .route(
            "open-university-products/find-by-course-unit-id/{id}",
            web::get().to(products_by_course_unit),
        )
        .route("persons/v1/{id}", web::get().to(person))
        .route("organisations/{id}", web::get().to(organisation));
}
