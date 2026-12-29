//! The {path} resource.

pub mod filters;
pub mod serializers;
pub mod views;

pub use filters::{model}Filters;
pub use serializers::{{{model}In, {model}Out}};
pub use views::{model}Resource;
