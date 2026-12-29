//! The application: its domains put together.
//!
//! Its tables, its migrations, its routes and its OpenAPI document follow
//! from [`app()`]. `zeste add domain` adds a line here per crate.

/// The application: every domain's models and API, and how users sign in.
///
/// The models are given in the order the domains point to each other.
pub fn app() -> zeste::Application {
    zeste::Application::new("Library", env!("CARGO_PKG_VERSION"))
        .models(catalog_models::migrations())
        .api(catalog_api::api())
        .with(site())
}

/// The site: every domain's pages, one site (`zeste add layer … pages`
/// adds a line here per crate).
pub fn site() -> zeste::pages::Pages {
    zeste::pages::Pages::new()
        .merge(catalog_pages::pages())
}
