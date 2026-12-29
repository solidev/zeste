//! The {path} resource.

use {models}::{model};
use zeste::Resource;

use super::filters::{model}Filters;
use super::serializers::{{{model}In, {model}Out}};

/// {who} the {path}.
#[derive(Resource)]
#[resource(
    model = {model},
    path = "{path}",
    out = {model}Out,
    filters = {model}Filters,
    input = {model}In,
    delete
)]
#[rule({rule})]
{reminder}pub struct {model}Resource;
