//! What `zeste add resource` writes: a resource's folder (`mod.rs`,
//! `serializers.rs`, `filters.rs`, `views.rs`), from `templates/resource/`
//! and the model's fields. Called by `add.rs`, and by `inspect`'s API
//! (its `mod.rs`, `filters.rs` and `views.rs`; it writes its own
//! serializers).

use super::{described, described_lower};
use crate::RuleArg;

/// A resource to write: its model and where it is, the model's fields as
/// its source has them, who it is for.
pub struct Resource<'a> {
    /// The model's name.
    pub model: &'a str,
    /// The crate the model is in, as Rust names it.
    pub models: &'a str,
    /// The resource's module, its folder in the api crate (`trains`).
    pub module: &'a str,
    /// Its URL path (`trains`).
    pub path: &'a str,
    /// The columns the model's behaviours write: the input leaves them
    /// out (`exclude(created, updated)`).
    pub excluded: &'a [String],
    /// Who reads and writes it: its `#[rule(…)]`.
    pub rule: RuleArg,
    /// Without the comments that recall the syntax.
    pub bare: bool,
}

impl Resource<'_> {
    /// The folder's `mod.rs`: its three modules and what they give.
    pub fn module(&self) -> String {
        format!(
            include_str!("../../templates/resource/mod.rs"),
            path = self.path,
            model = self.model
        )
    }

    /// `serializers.rs`: what goes out (every column, a key under its
    /// relation's name) and what can be written (every column but the key
    /// and those the model's behaviours write), each generated from the
    /// model's columns (`#[zeste::serializer]`, `#[zeste::input]`): their
    /// types, lengths, keys and defaults are the model's.
    pub fn serializers(&self) -> String {
        let model = self.model;
        let excluded = match self.excluded {
            [] => String::new(),
            names => format!(", exclude({})", names.join(", ")),
        };
        let (out_reminder, in_reminder) = match self.bare {
            true => ("", ""),
            false => (
                include_str!("../../templates/resource/serializer-reminder.rs"),
                include_str!("../../templates/resource/input-reminder.rs"),
            ),
        };
        let body = |reminder: &str| match reminder {
            "" => ";\n".to_owned(),
            text => format!(" {{\n{text}}}\n"),
        };
        format!(
            "//! {model} serializers.\n\nuse {models}::{model};\n\n\
             /// {described} as the API shows it: every column.\n\
             #[zeste::serializer(model = {model}, fields = all, mandatory(id))]\n\
             pub struct {model}Out{out}\n\
             /// What can be written on {lower}.\n\
             #[zeste::input(model = {model}, fields = all{excluded})]\n\
             pub struct {model}In{input}",
            models = self.models,
            described = described(model),
            lower = described_lower(model),
            out = body(out_reminder),
            input = body(in_reminder),
        )
    }

    /// `filters.rs`: the list's filters, none at first.
    pub fn filters(&self) -> String {
        let (model, models) = (self.model, self.models);
        let reminder = match self.bare {
            true => String::new(),
            false => format!(
                include_str!("../../templates/resource/filters-reminder.rs"),
                model = model
            ),
        };
        format!(
            include_str!("../../templates/resource/filters.rs"),
            model = model,
            models = models,
            path = self.path,
            reminder = reminder
        )
    }

    /// `views.rs`: the resource, its model, serializers and filters, its rule.
    pub fn views(&self) -> String {
        let (model, models) = (self.model, self.models);
        let rule = self.rule.name();
        let who = match self.rule {
            RuleArg::Anyone => "Everyone reads and writes",
            RuleArg::Authenticated => "Signed-in users read and write",
            RuleArg::Staff => "The staff read and write",
            RuleArg::Superuser => "Superusers read and write",
        };
        let reminder = match self.bare {
            true => String::new(),
            false => format!(
                include_str!("../../templates/resource/views-reminder.rs"),
                model = model
            ),
        };
        format!(
            include_str!("../../templates/resource/views.rs"),
            model = model,
            models = models,
            path = self.path,
            who = who,
            rule = rule,
            reminder = reminder
        )
    }
}
