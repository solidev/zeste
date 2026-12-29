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
        .api(catalog_api::api())
        // ANCHOR: auth
        .with(
            zeste_auth::Auth::<zeste_auth::models::User>::from_env()
                .expect("ZESTE_JWT_SECRET")
                .groups(zeste_auth::models::groups())
                // A browser signs in with cookies (over http in development).
                .cookies(zeste_auth::Cookies::new().insecure())
                .without_codes()
                .without_reset(),
        )
        // ANCHOR_END: auth
        .with(site())
}

// ANCHOR: site
/// The site: every domain's pages, one site (`zeste add layer … pages`
/// adds a line here per crate).
pub fn site() -> zeste::pages::Pages<catalog_pages::Lang> {
    zeste::pages::Pages::new()
        .merge(catalog_pages::pages())
        // A page refuses an anonymous reader: to the sign-in page.
        .sign_in("sign_in")
        // The site's address, before the paths of a feed and a sitemap.
        .origin("https://library.example")
}
// ANCHOR_END: site
