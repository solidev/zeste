//! zeste-auth's routes below its prefix: who am I (`/auth/me`, the basic
//! identity and the application's serializer and input), changing one's
//! password, rotating refresh tokens, signing out (one token, everywhere),
//! the parts left out, the commands `createsuperuser` and
//! `changepassword`, the OpenAPI document and `zeste check`.
//!
//! The applications and the helpers are here; the tests in `auth_routes/`.

use std::sync::Mutex;

use accounts_models::User;
use serde_json::{Value, json};
use zeste::mail::{Mailer, Memory};
use zeste::prelude::*;
use zeste::testing::{Client, Test};
use zeste_auth::Auth;

/// Few iterations: a debug build hashes slowly.
const ITERATIONS: u32 = 1000;

fn with(auth: Auth<User>) -> zeste::Application {
    sample::bare_app()
        .with(Mailer::new(Memory::new()).from("The railway <noreply@railway.example>"))
        .with(
            auth.iterations(ITERATIONS)
                .groups(accounts_models::auth_groups()),
        )
}

/// The plugin as the sample has it: `/auth/me` by the accounts' API,
/// refresh tokens rotated.
fn railway() -> zeste::Application {
    with(
        Auth::new("test-secret")
            .me::<accounts_api::MeOut, accounts_api::MeIn>()
            .rotate_refresh(),
    )
}

/// The plugin by default: `/auth/me` answers the basic identity.
fn plain() -> zeste::Application {
    with(Auth::new("test-secret"))
}

async fn post(client: &Client, path: &str, body: Value) -> (u16, Value) {
    let answer = client.post(path).json(&body).await;
    (answer.status(), answer.json())
}

async fn ana(t: &Test) -> zeste::testing::User {
    t.user("ana")
        .email("ana@railway.example")
        .password("ana-password")
        .groups(["drivers"])
        .await
}

#[path = "auth_routes/api_tokens.rs"]
mod api_tokens;

#[path = "auth_routes/cookies.rs"]
mod cookies;

#[path = "auth_routes/jar.rs"]
mod jar;

#[path = "auth_routes/me.rs"]
mod me;

#[path = "auth_routes/passwords.rs"]
mod passwords;

#[path = "auth_routes/session.rs"]
mod session;
#[path = "auth_routes/sign_out.rs"]
mod sign_out;

#[path = "auth_routes/tokens.rs"]
mod tokens;

#[path = "auth_routes/urls.rs"]
mod urls;

#[path = "auth_routes/commands.rs"]
mod commands;
