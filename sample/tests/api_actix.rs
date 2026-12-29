//! The HTTP cases of `common/api_cases.rs`, served by actix-web. On
//! PostgreSQL (see `common/mod.rs` for the environment variable).
#![cfg(feature = "actix")]

#[path = "common/api_cases.rs"]
mod api_cases;
mod common;

use zeste::testing::Test;

use actix_web::{App, test, web};
use serde_json::Value;
use zeste::prelude::Db;

/// The database, and the application served (the railway, or the railway
/// and a resource of a case's own).
struct Actix(Db, fn() -> zeste::Application);

impl Actix {
    /// The railway on `db`.
    fn of(db: Db) -> Self {
        Actix(db, sample::app)
    }
}

impl api_cases::Client for Actix {
    async fn request(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (u16, Value) {
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new((self.1)().state(self.0.clone())))
                .configure(|cfg| (self.1)().configure(cfg)),
        )
        .await;
        let mut request = match method {
            "POST" => test::TestRequest::post(),
            "PUT" => test::TestRequest::put(),
            "PATCH" => test::TestRequest::patch(),
            "DELETE" => test::TestRequest::delete(),
            _ => test::TestRequest::get(),
        }
        .uri(uri);
        if let Some(token) = token {
            request = request.insert_header(("Authorization", format!("Bearer {token}")));
        }
        if let Some(body) = body {
            request = request.set_json(body);
        }
        let res = test::call_service(&app, request.to_request()).await;
        let status = res.status().as_u16();
        let bytes = test::read_body(res).await;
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
    api_cases::list_default_response(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn field_selection(t: Test) {
    let db = t.db.clone();
    api_cases::field_selection(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn nested_selection_and_filters(t: Test) {
    let db = t.db.clone();
    api_cases::nested_selection_and_filters(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn computed_values(t: Test) {
    let db = t.db.clone();
    api_cases::computed_values(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn filters(t: Test) {
    let db = t.db.clone();
    api_cases::filters(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn search_and_ordering(t: Test) {
    let db = t.db.clone();
    api_cases::search_and_ordering(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn pagination(t: Test) {
    let db = t.db.clone();
    api_cases::pagination(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn retrieve(t: Test) {
    let db = t.db.clone();
    api_cases::retrieve(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn rules_say_who_may_do_what(t: Test) {
    let db = t.db.clone();
    api_cases::rules_say_who_may_do_what(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn the_mode_says_which_rows_and_which_fields(t: Test) {
    let db = t.db.clone();
    api_cases::the_mode_says_which_rows_and_which_fields(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn an_action_reads_its_parameters(t: Test) {
    let db = t.db.clone();
    api_cases::an_action_reads_its_parameters(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn an_action_reads_its_body(t: Test) {
    let db = t.db.clone();
    api_cases::an_action_reads_its_body(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn stations_write(t: Test) {
    let db = t.db.clone();
    api_cases::stations_write(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_deletion_is_tried_first(t: Test) {
    let db = t.db.clone();
    api_cases::a_deletion_is_tried_first(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn hooks_check_what_fields_must_be_together(t: Test) {
    let db = t.db.clone();
    api_cases::hooks_check_what_fields_must_be_together(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn booking(t: Test) {
    let db = t.db.clone();
    api_cases::booking(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_models_hook_runs_on_a_patch(t: Test) {
    let db = t.db.clone();
    api_cases::a_models_hook_runs_on_a_patch(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_many_to_many_is_written_as_a_set(t: Test) {
    let db = t.db.clone();
    api_cases::a_many_to_many_is_written_as_a_set(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_list_action_maps_the_lists_rows(t: Test) {
    let db = t.db.clone();
    api_cases::a_list_action_maps_the_lists_rows(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_list_and_an_object_action_share_a_name(t: Test) {
    let db = t.db.clone();
    api_cases::a_list_and_an_object_action_share_a_name(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn limits_are_answers_in_words(t: Test) {
    let db = t.db.clone();
    api_cases::limits_are_answers_in_words(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn keys_that_are_not_integers(t: Test) {
    let db = t.db.clone();
    api_cases::keys_that_are_not_integers(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_view_and_an_endpoint(t: Test) {
    let db = t.db.clone();
    api_cases::a_view_and_an_endpoint(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_resource_action_reads_a_segment(t: Test) {
    let db = t.db.clone();
    api_cases::a_resource_action_reads_a_segment(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn who_am_i(t: Test) {
    let db = t.db.clone();
    api_cases::who_am_i(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn nested_routes(t: Test) {
    let db = t.db.clone();
    api_cases::nested_routes(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_list_without_pagination(t: Test) {
    let db = t.db.clone();
    api_cases::a_list_without_pagination(&db, &Actix::of(db.clone())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn beyond_max_rows_a_400(t: Test) {
    let db = t.db.clone();
    let app = Actix(db.clone(), api_cases::with_few_regions);
    api_cases::beyond_max_rows_a_400(&db, &app).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn grants_of_lines(t: Test) {
    let db = t.db.clone();
    api_cases::grants_of_lines(&db, &Actix::of(db.clone())).await;
}
