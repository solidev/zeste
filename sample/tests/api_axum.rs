//! The HTTP cases of `common/api_cases.rs`, served by axum. On PostgreSQL
//! (see `common/mod.rs` for the environment variable).
#![cfg(feature = "axum")]

#[path = "common/api_cases.rs"]
mod api_cases;
mod common;

use zeste::testing::Test;

use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;
use zeste::prelude::Db;

/// The database, and the application served (the railway, or the railway
/// and a resource of a case's own).
struct Axum(Db, fn() -> zeste::Application);

impl Axum {
    /// The railway on `db`.
    fn of(db: Db) -> Self {
        Axum(db, sample::app)
    }
}

impl api_cases::Client for Axum {
    async fn request(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (u16, Value) {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let body = match body {
            Some(body) => Body::from(body.to_string()),
            None => Body::empty(),
        };
        let res = (self.1)()
            .router((self.1)().state(self.0.clone()))
            .oneshot(request.body(body).expect("request"))
            .await
            .expect("the router never fails");
        let status = res.status().as_u16();
        let bytes = res.into_body().collect().await.expect("body").to_bytes();
        // A response without JSON body (405 from the router) reads as null.
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
}

#[zeste::test(seed = "../seed.sql")]
async fn list_default_response(t: Test) {
    let db = t.db.clone();
    api_cases::list_default_response(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn field_selection(t: Test) {
    let db = t.db.clone();
    api_cases::field_selection(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn nested_selection_and_filters(t: Test) {
    let db = t.db.clone();
    api_cases::nested_selection_and_filters(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn computed_values(t: Test) {
    let db = t.db.clone();
    api_cases::computed_values(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn filters(t: Test) {
    let db = t.db.clone();
    api_cases::filters(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn search_and_ordering(t: Test) {
    let db = t.db.clone();
    api_cases::search_and_ordering(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn pagination(t: Test) {
    let db = t.db.clone();
    api_cases::pagination(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn retrieve(t: Test) {
    let db = t.db.clone();
    api_cases::retrieve(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn rules_say_who_may_do_what(t: Test) {
    let db = t.db.clone();
    api_cases::rules_say_who_may_do_what(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn the_mode_says_which_rows_and_which_fields(t: Test) {
    let db = t.db.clone();
    api_cases::the_mode_says_which_rows_and_which_fields(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn an_action_reads_its_parameters(t: Test) {
    let db = t.db.clone();
    api_cases::an_action_reads_its_parameters(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn an_action_reads_its_body(t: Test) {
    let db = t.db.clone();
    api_cases::an_action_reads_its_body(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn stations_write(t: Test) {
    let db = t.db.clone();
    api_cases::stations_write(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_deletion_is_tried_first(t: Test) {
    let db = t.db.clone();
    api_cases::a_deletion_is_tried_first(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn hooks_check_what_fields_must_be_together(t: Test) {
    let db = t.db.clone();
    api_cases::hooks_check_what_fields_must_be_together(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn booking(t: Test) {
    let db = t.db.clone();
    api_cases::booking(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_models_hook_runs_on_a_patch(t: Test) {
    let db = t.db.clone();
    api_cases::a_models_hook_runs_on_a_patch(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_many_to_many_is_written_as_a_set(t: Test) {
    let db = t.db.clone();
    api_cases::a_many_to_many_is_written_as_a_set(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_list_action_maps_the_lists_rows(t: Test) {
    let db = t.db.clone();
    api_cases::a_list_action_maps_the_lists_rows(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_list_and_an_object_action_share_a_name(t: Test) {
    let db = t.db.clone();
    api_cases::a_list_and_an_object_action_share_a_name(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn limits_are_answers_in_words(t: Test) {
    let db = t.db.clone();
    api_cases::limits_are_answers_in_words(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn keys_that_are_not_integers(t: Test) {
    let db = t.db.clone();
    api_cases::keys_that_are_not_integers(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_view_and_an_endpoint(t: Test) {
    let db = t.db.clone();
    api_cases::a_view_and_an_endpoint(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_resource_action_reads_a_segment(t: Test) {
    let db = t.db.clone();
    api_cases::a_resource_action_reads_a_segment(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn who_am_i(t: Test) {
    let db = t.db.clone();
    api_cases::who_am_i(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn nested_routes(t: Test) {
    let db = t.db.clone();
    api_cases::nested_routes(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_list_without_pagination(t: Test) {
    let db = t.db.clone();
    api_cases::a_list_without_pagination(&db, &Axum::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn beyond_max_rows_a_400(t: Test) {
    let db = t.db.clone();
    let app = Axum(db.clone(), api_cases::with_few_regions);
    api_cases::beyond_max_rows_a_400(&db, &app).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn grants_of_lines(t: Test) {
    let db = t.db.clone();
    api_cases::grants_of_lines(&db, &Axum::of(db.clone())).await;
}
