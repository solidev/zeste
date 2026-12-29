//! The loans resource.

pub mod filters;
pub mod serializers;
pub mod views;

pub use filters::LoanFilters;
pub use serializers::{LoanIn, LoanOut};
pub use views::LoanResource;
