//! The books resource.

pub mod filters;
pub mod serializers;
pub mod views;

pub use filters::BookFilters;
pub use serializers::{BookIn, BookOut};
pub use views::BookResource;
