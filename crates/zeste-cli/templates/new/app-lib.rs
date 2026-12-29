//! The application: its domains put together.
//!
//! Its tables, its migrations, its routes and its OpenAPI document follow
//! from [`app()`]. `zeste add domain` adds a line here per crate.

/// The application: every domain's models and API, and how users sign in.
///
/// The models are given in the order the domains point to each other.
pub fn app() -> zeste::Application {{
    zeste::Application::new({title:?}, env!("CARGO_PKG_VERSION"))
}}
