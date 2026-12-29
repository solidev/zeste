//! {model} filters.

use {models}::{model};
use zeste::FilterSet;

/// What the list of {path} filters on.
#[derive(Debug, Default, FilterSet)]
#[filterset(model = {model})]
pub struct {model}Filters {{
{reminder}}}
