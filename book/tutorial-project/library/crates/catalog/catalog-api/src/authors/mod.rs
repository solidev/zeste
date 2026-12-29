//! The authors resource.

pub mod filters;
pub mod serializers;
pub mod views;

pub use filters::AuthorFilters;
pub use serializers::{AuthorIn, AuthorOut};
pub use views::AuthorResource;
