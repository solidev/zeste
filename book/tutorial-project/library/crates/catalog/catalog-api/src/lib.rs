//! catalog: the resources.
//!
//! One folder per resource: `serializers.rs` (what goes out, what can be
//! written), `filters.rs`, `views.rs` (the resource: rules, search,
//! ordering).

pub mod authors;
pub mod books;

/// The API of this domain: its resources, mounted by the application.
pub fn api() -> zeste::api::Api {
    zeste::api::Api::new("catalog")
        .resource::<books::BookResource>()
        .resource::<authors::AuthorResource>()
}
