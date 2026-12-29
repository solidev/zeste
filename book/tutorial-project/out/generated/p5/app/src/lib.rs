//! The application: its domains put together.
//!
//! Its tables, its migrations, its routes and its OpenAPI document follow
//! from [`app()`]. `zeste add domain` adds a line here per crate.

/// The application: every domain's models and API, and how users sign in.
///
/// The models are given in the order the domains point to each other.
pub fn app() -> zeste::Application {
    zeste::Application::new("Library", env!("CARGO_PKG_VERSION"))
        .models(zeste_auth::models::migrations())
        .models(catalog_models::migrations())
        .models(lending_models::migrations())
        .api(catalog_api::api())
        .api(lending_api::api())
        .with(
            zeste_auth::Auth::<zeste_auth::models::User>::from_env()
                .expect("ZESTE_JWT_SECRET")
                .groups(zeste_auth::models::groups())
                // No mailer yet: the routes that send mails are left out.
                .without_codes()
                .without_reset(),
        )
}
