//! What `zeste add pages` writes: a page set's folder, its module
//! (`src/<module>/mod.rs`: the input, the set, its templates' structs) and
//! its templates beside it, from `templates/pages/` and the model's
//! fields.

use zeste_cli::RuleArg;

mod keys;

pub use keys::KeyTarget;

/// A page set to write: its model, where it is, its fields, who reads it.
pub struct PageSet<'a> {
    /// The model's name.
    pub model: &'a str,
    /// The crate the model is in, as Rust names it.
    pub models: &'a str,
    /// The module (`books`), the prefix of its pages' names.
    pub module: &'a str,
    /// Its URL path (`books`).
    pub path: &'a str,
    /// The model's fields (name, type as written).
    pub fields: &'a [(String, String)],
    /// The columns the model's behaviours write: the forms leave them out.
    pub excluded: &'a [String],
    /// The models its keys name, found: each a `<select>` in its form.
    pub keys: &'a [KeyTarget],
    /// Who reads its list and its pages.
    pub rule: RuleArg,
    /// Without the comments that recall the syntax.
    pub bare: bool,
}

/// The fields a page shows and a form writes: not the key, not those
/// the behaviours write.
fn shown<'a>(set: &'a PageSet) -> impl Iterator<Item = &'a (String, String)> {
    set.fields
        .iter()
        .filter(|(name, _)| name != "id" && !set.excluded.contains(name))
}

impl PageSet<'_> {
    /// `src/<module>/mod.rs`.
    pub fn module(&self) -> String {
        let readers = match self.rule {
            RuleArg::Staff => String::new(),
            rule => format!("#[rule({}, actions(list, detail))]\n", rule.name()),
        };
        let reminder = match self.bare {
            true => "",
            false => include_str!("../templates/pages/reminder.rs"),
        };
        let excluded = match self.excluded {
            [] => String::new(),
            names => format!(", exclude({})", names.join(", ")),
        };
        let label = shown(self).find(|(_, ty)| ty == "String").map_or(
            "zeste::pages::set::key_text(&row)".to_owned(),
            |(name, _)| format!("row.{name}"),
        );
        let keys = keys::keys(self);
        let [key_imports, option_fields, option_reads, option_names] = keys::module_parts(&keys);
        let page = if keys.is_empty() { "_" } else { "page" };
        format!(
            include_str!("../templates/pages/module.rs"),
            key_imports = key_imports,
            option_fields = option_fields,
            option_reads = option_reads,
            option_names = option_names,
            page = page,
            path = self.path,
            module = self.module,
            models = self.models,
            model = self.model,
            lower = self.model.to_lowercase(),
            excluded = excluded,
            who = who(self.rule),
            readers = readers,
            reminder = reminder,
            label = label,
        )
    }

    /// The four templates, by file name: `list.html`, `detail.html`,
    /// `form.html`, `delete.html`.
    pub fn templates(&self) -> Vec<(&'static str, String)> {
        let fill = |text: &str, fields: &str| {
            text.replace("@TITLE@", &title(self.path))
                .replace("@MODEL@", self.model)
                .replace("@LOWER@", &self.model.to_lowercase())
                .replace("@FIELDS@", fields)
        };
        let shown_fields: String = shown(self).map(|(n, ty)| detail_line(n, ty)).collect();
        let keys = keys::keys(self);
        let form_fields: String = shown(self)
            .map(|(n, ty)| {
                let key = keys
                    .iter()
                    .find(|k| n.strip_suffix("_id") == Some(k.field.as_str()));
                match key {
                    Some(key) => keys::form_line(key),
                    None => form_line(n, ty),
                }
            })
            .collect();
        vec![
            (
                "list.html",
                fill(include_str!("../templates/pages/list.html"), ""),
            ),
            (
                "detail.html",
                fill(
                    include_str!("../templates/pages/detail.html"),
                    &shown_fields,
                ),
            ),
            (
                "form.html",
                fill(include_str!("../templates/pages/form.html"), &form_fields),
            ),
            (
                "delete.html",
                fill(include_str!("../templates/pages/delete.html"), ""),
            ),
        ]
    }
}

/// The macros of a form's fields, `templates/fields.html`.
pub const FIELDS_HTML: &str = include_str!("../templates/pages/fields.html");

/// Who reads the pages, in words.
fn who(rule: RuleArg) -> &'static str {
    match rule {
        RuleArg::Anyone => "Everyone may",
        RuleArg::Authenticated => "Signed-in users",
        RuleArg::Staff => "The staff may",
        RuleArg::Superuser => "Superusers",
    }
}

/// A path as a page's title: `books` is `Books`.
fn title(path: &str) -> String {
    let last = path
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .replace(['-', '_'], " ");
    let mut chars = last.chars();
    chars
        .next()
        .map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

/// A field on the detail page: a text as it is, a number or a boolean
/// written, anything else as Rust shows it.
fn detail_line(name: &str, ty: &str) -> String {
    let value = match ty {
        "String" | "bool" | "i16" | "i32" | "i64" | "f32" | "f64" => {
            format!("{{{{ object.{name} }}}}")
        }
        "Option<String>" => format!("{{{{ object.{name}.as_deref().unwrap_or_default() }}}}"),
        _ => format!("{{{{ \"{{:?}}\"|format(object.{name}) }}}}"),
    };
    format!("  <dt>{name}</dt><dd>{value}</dd>\n")
}

/// A field of the form: a checkbox for a boolean, a date or number input
/// for those types, a text input for the rest; a key's field (its target
/// not found) named without its `_id`, as the input names it.
fn form_line(name: &str, ty: &str) -> String {
    let bare = ty.trim_start_matches("Option<").trim_end_matches('>');
    let field = match name.strip_suffix("_id") {
        Some(key) if bare.ends_with("Id") => key,
        _ => name,
    };
    let call = match (ty, bare) {
        ("bool", _) => "checkbox(form, @F@, @F@)".to_owned(),
        (_, "Date" | "civil::Date" | "jiff::civil::Date") => typed("date", ""),
        (_, "DateTime" | "civil::DateTime" | "jiff::civil::DateTime") => {
            typed("datetime-local", "")
        }
        (_, "i16" | "i32" | "i64") => typed("number", "1"),
        (_, "f32" | "f64") => typed("number", "any"),
        _ => "text(form, @F@, @F@)".to_owned(),
    };
    let call = call.replace("@F@", &format!("\"{field}\""));
    format!("  {{% call f::{call} %}}{{% endcall %}}\n")
}

/// The call of the `typed` macro: an input of `kind`, its `step`.
fn typed(kind: &str, step: &str) -> String {
    format!("typed(form, @F@, @F@, \"{kind}\", \"{step}\")")
}

#[cfg(test)]
mod tests;
