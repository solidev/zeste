//! The HTTP cases of `common/api_cases.rs`, served by zeste's own dispatch
//! through the tests' client (`zeste::testing::Client`): no web framework,
//! each answer held to the OpenAPI document. Each case in a transaction
//! rolled back, on the shared schema seeded once.

#[path = "common/api_cases.rs"]
mod api_cases;
#[path = "api_zeste/dates.rs"]
mod dates;

use serde_json::Value;
use zeste::testing::{Client, Test};

struct Zeste(Client);

impl api_cases::Client for Zeste {
    async fn request(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (u16, Value) {
        let mut request = self.0.request(method, uri);
        if let Some(token) = token {
            request = request.token(token);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let answer = request.await;
        // A response without JSON body (a 405) reads as null.
        (
            answer.status(),
            serde_json::from_slice(answer.bytes()).unwrap_or(Value::Null),
        )
    }
}

#[zeste::test(seed = "../seed.sql")]
async fn list_default_response(t: Test) {
    api_cases::list_default_response(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn field_selection(t: Test) {
    api_cases::field_selection(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn nested_selection_and_filters(t: Test) {
    api_cases::nested_selection_and_filters(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn computed_values(t: Test) {
    api_cases::computed_values(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn filters(t: Test) {
    api_cases::filters(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn search_and_ordering(t: Test) {
    api_cases::search_and_ordering(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn pagination(t: Test) {
    api_cases::pagination(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn retrieve(t: Test) {
    api_cases::retrieve(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn rules_say_who_may_do_what(t: Test) {
    api_cases::rules_say_who_may_do_what(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn the_mode_says_which_rows_and_which_fields(t: Test) {
    api_cases::the_mode_says_which_rows_and_which_fields(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn an_action_reads_its_parameters(t: Test) {
    api_cases::an_action_reads_its_parameters(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn an_action_reads_its_body(t: Test) {
    api_cases::an_action_reads_its_body(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn stations_write(t: Test) {
    api_cases::stations_write(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_deletion_is_tried_first(t: Test) {
    api_cases::a_deletion_is_tried_first(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn hooks_check_what_fields_must_be_together(t: Test) {
    api_cases::hooks_check_what_fields_must_be_together(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn booking(t: Test) {
    api_cases::booking(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_models_hook_runs_on_a_patch(t: Test) {
    api_cases::a_models_hook_runs_on_a_patch(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_many_to_many_is_written_as_a_set(t: Test) {
    api_cases::a_many_to_many_is_written_as_a_set(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_list_action_maps_the_lists_rows(t: Test) {
    api_cases::a_list_action_maps_the_lists_rows(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_list_and_an_object_action_share_a_name(t: Test) {
    api_cases::a_list_and_an_object_action_share_a_name(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn limits_are_answers_in_words(t: Test) {
    api_cases::limits_are_answers_in_words(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn keys_that_are_not_integers(t: Test) {
    api_cases::keys_that_are_not_integers(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_view_and_an_endpoint(t: Test) {
    api_cases::a_view_and_an_endpoint(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_resource_action_reads_a_segment(t: Test) {
    api_cases::a_resource_action_reads_a_segment(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn who_am_i(t: Test) {
    api_cases::who_am_i(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn nested_routes(t: Test) {
    api_cases::nested_routes(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn a_list_without_pagination(t: Test) {
    api_cases::a_list_without_pagination(&t.db, &Zeste(t.client())).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn beyond_max_rows_a_400(t: Test) {
    let app = api_cases::with_few_regions();
    let client = Client::new(&app, &t.db);
    api_cases::beyond_max_rows_a_400(&t.db, &Zeste(client)).await;
}

#[zeste::test(seed = "../seed.sql")]
async fn grants_of_lines(t: Test) {
    api_cases::grants_of_lines(&t.db, &Zeste(t.client())).await;
}
