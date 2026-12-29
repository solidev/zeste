//! Who shares a kept answer (`By`): per user (the default, in
//! `cache.rs`), per groups, for everyone, by a key of the application's.

use super::*;
use sample::api::fleet::trains::TrainResource;
use sample::api::network::stations::StationResource;
use std::time::Duration;
use zeste::cache::{By, Cache};

/// What the cache said of an answer.
fn state_of(headers: &[(String, String)]) -> String {
    header(headers, "x-zeste-cache").unwrap_or("").to_owned()
}

/// The application with the cache `cache`, and a `GET` by a token.
async fn get(
    app: &zeste::Application,
    state: &zeste::api::AppState,
    token: Option<&str>,
    uri: &str,
) -> (u16, String) {
    let (status, headers, _) = request(app, state, token, "GET", uri, None, &[]).await;
    (status, state_of(&headers))
}

#[zeste::test(seed = "../../seed.sql")]
async fn kept_per_groups(t: Test) {
    // carol joins alice's group (shippers): the two share their entries;
    // bob (drivers and shippers) has his own.
    t.db.execute_sql(
        "INSERT INTO accounts_user_groups (user_id, group_id) VALUES (5, 2)",
        &[],
    )
    .await
    .unwrap();
    let app = sample::bare_app()
        .with(Cache::memory().resource_by::<StationResource>(Duration::from_secs(60), By::Groups));
    let state = app.state(t.db.clone());
    let uri = "/stations?ordering=name";
    assert_eq!(get(&app, &state, Some("alice-token"), uri).await.1, "miss");
    assert_eq!(get(&app, &state, Some("carol-token"), uri).await.1, "hit");
    assert_eq!(get(&app, &state, Some("bob-token"), uri).await.1, "miss");
    // The anonymous share theirs, not the signed-in's.
    assert_eq!(get(&app, &state, None, uri).await.1, "miss");
    assert_eq!(get(&app, &state, None, uri).await.1, "hit");
}

#[zeste::test(seed = "../../seed.sql")]
async fn kept_for_everyone(t: Test) {
    let app = sample::bare_app().with(
        Cache::memory()
            .resource_by::<StationResource>(Duration::from_secs(60), By::Everyone)
            .resource_by::<TrainResource>(Duration::from_secs(60), By::Everyone),
    );
    let state = app.state(t.db.clone());
    let uri = "/stations?ordering=name";
    assert_eq!(get(&app, &state, None, uri).await.1, "miss");
    assert_eq!(get(&app, &state, Some("alice-token"), uri).await.1, "hit");
    assert_eq!(get(&app, &state, Some("root-token"), uri).await.1, "hit");
    // The rule is asked first: the anonymous, whom the trains' rule
    // refuses, are not sent what alice was.
    assert_eq!(
        get(&app, &state, Some("alice-token"), "/trains").await.1,
        "miss"
    );
    assert_eq!(
        get(&app, &state, None, "/trains").await,
        (401, String::new())
    );
}

#[zeste::test(seed = "../../seed.sql")]
async fn kept_by_a_key_of_ones_own(t: Test) {
    // The user's home station: alice's is Rennes (2), bob's Brest (3),
    // carol has none, as the anonymous.
    let home = |ctx: &zeste::api::Ctx| match ctx.user.as_ref().map(|u| u.id.to_string()) {
        Some(id) if id == "3" || id == "5" => "west".to_owned(),
        Some(id) => format!("user {id}"),
        None => "nobody".to_owned(),
    };
    let app = sample::bare_app().with(
        Cache::memory().resource_by::<StationResource>(Duration::from_secs(60), By::custom(home)),
    );
    let state = app.state(t.db.clone());
    let uri = "/stations?ordering=name";
    assert_eq!(get(&app, &state, Some("alice-token"), uri).await.1, "miss");
    assert_eq!(get(&app, &state, Some("carol-token"), uri).await.1, "hit");
    assert_eq!(get(&app, &state, Some("bob-token"), uri).await.1, "miss");
}

/// A nested form kept by groups is kept per user (its parents are read
/// through their own rules), unless the application checked it
/// (`Config::checked`, the option `cache_by_checked`).
#[zeste::test(seed = "../../seed.sql")]
async fn a_nested_form_shared_when_checked(t: Test) {
    t.db.execute_sql(
        "INSERT INTO accounts_user_groups (user_id, group_id) VALUES (5, 2)",
        &[],
    )
    .await
    .unwrap();
    let uri = "/regions/1/stations?ordering=name";
    let by_groups = |checked| {
        sample::bare_app().with(
            Cache::memory().config::<StationResource>(zeste::cache::Config {
                ttl: Duration::from_secs(60),
                by: By::Groups,
                checked,
            }),
        )
    };
    let app = by_groups(false);
    let state = app.state(t.db.clone());
    assert_eq!(get(&app, &state, Some("alice-token"), uri).await.1, "miss");
    assert_eq!(get(&app, &state, Some("carol-token"), uri).await.1, "miss");
    let app = by_groups(true);
    let state = app.state(t.db.clone());
    assert_eq!(get(&app, &state, Some("alice-token"), uri).await.1, "miss");
    assert_eq!(get(&app, &state, Some("carol-token"), uri).await.1, "hit");
}
