//! Signing in to the railway with zeste-auth: tokens, refresh, passwords
//! hashed again, reset and sign-in codes by mail, the master password,
//! sign-in by address, limits.
//!
//! The application, the helpers and the crate's own models are here; in
//! `auth/`: tokens, what goes by mail, the master password and the limits.

mod common;

use zeste::testing::Test;

use accounts_models::User;
use serde_json::{Value, json};
use zeste::mail::{Mailer, Memory};
use zeste_auth::Auth;

/// Few iterations: a debug build hashes slowly.
const ITERATIONS: u32 = 1000;

async fn call(
    app: &zeste::Application,
    state: &zeste::api::AppState,
    method: &str,
    uri: &str,
    bearer: Option<&str>,
    body: Value,
    from: Option<&str>,
) -> (u16, Value) {
    let client = zeste::testing::Client::with_state(app, state.clone());
    let mut request = client.request(method, uri).json(&body);
    if let Some(token) = bearer {
        request = request.token(token);
    }
    if let Some(from) = from {
        request = request.peer(format!("{from}:40000").parse().unwrap());
    }
    let answer = request.await;
    (answer.status(), answer.json())
}

fn app(memory: &Memory, auth: Auth<User>) -> zeste::Application {
    sample::bare_app()
        .with(Mailer::new(memory.clone()).from("The railway <noreply@railway.example>"))
        .with(auth.groups(accounts_models::auth_groups()))
}

fn auth() -> Auth<User> {
    Auth::new("test-secret").iterations(ITERATIONS)
}

async fn passwords(db: &zeste::prelude::Db) {
    // By the plugin's rules: its iterations, its minimum length.
    let passwords = zeste_auth::passwords::<User>(&app(&Memory::new(), auth())).unwrap();
    for (id, password) in [
        (1, "root-password"),
        (3, "alice-password"),
        (4, "bob-password"),
    ] {
        passwords.set(db, id, password).await.unwrap();
    }
    // Too short for the plugin: refused, as a reset is.
    assert!(passwords.set(db, 1, "x").await.is_err());
}

/// The crate's own models, for an application without users of its own.
#[tokio::test]
async fn the_crates_own_models() {
    let Some(db) = common::fresh("auth_models").await else {
        return;
    };
    zeste::migrations::migrate(
        &db,
        &[zeste_auth::models::migrations(), zeste_auth::migrations()],
        false,
    )
    .await
    .unwrap();
    db.execute_sql(
        "INSERT INTO auth_user (id, username, email) VALUES (1, 'ana', 'ana@example.org')",
        &[],
    )
    .await
    .unwrap();
    db.execute_sql(
        "INSERT INTO auth_group (id, slug) VALUES (1, 'drivers')",
        &[],
    )
    .await
    .unwrap();
    db.execute_sql(
        "INSERT INTO auth_user_groups (user_id, group_id) VALUES (1, 1)",
        &[],
    )
    .await
    .unwrap();
    let app = zeste::Application::new("models", "0").with(
        Auth::<zeste_auth::models::User>::new("s")
            .iterations(ITERATIONS)
            .groups(zeste_auth::models::groups()),
    );
    zeste_auth::passwords::<zeste_auth::models::User>(&app)
        .unwrap()
        .set(&db, 1, "ana-password")
        .await
        .unwrap();
    let state = app.state(db);
    let (status, pair) = call(
        &app,
        &state,
        "POST",
        "/auth/token",
        None,
        json!({ "username": "ana", "password": "ana-password" }),
        None,
    )
    .await;
    assert_eq!(status, 200, "{pair}");
    // The groups reach the identity.
    let identity = state
        .auth
        .authenticate(
            &state.db,
            Some(&format!("Bearer {}", pair["access"].as_str().unwrap())),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(identity.groups, ["drivers"]);
}

#[path = "auth/tokens.rs"]
mod tokens;

#[path = "auth/by_mail.rs"]
mod by_mail;

#[path = "auth/limits.rs"]
mod limits;

#[path = "auth/hashers.rs"]
mod hashers;

#[path = "auth/identity_cache.rs"]
mod identity_cache;

#[path = "auth/locals.rs"]
mod locals;
