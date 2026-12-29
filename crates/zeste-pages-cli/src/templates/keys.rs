//! A page set's form and its model's keys: each key a `<select>` of the
//! target's rows (every row: a start, for a select filtered by another
//! field or a typeahead on the API, past a few hundred rows).

use super::PageSet;

/// A key's target model, as `zeste add pages` found it.
pub struct KeyTarget {
    /// The model's name (`Author`).
    pub model: String,
    /// Its path (`catalog_models::Author`).
    pub path: String,
    /// Its field an option shows (`name`), else its key.
    pub label: Option<String>,
}

/// A key of the form: its field as the input names it (`author`), its
/// target, whether it may be empty.
pub(super) struct Key<'a> {
    pub(super) field: String,
    pub(super) target: &'a KeyTarget,
    pub(super) nullable: bool,
}

impl Key<'_> {
    /// The template's field of its options: `author_options`.
    pub(super) fn options(&self) -> String {
        format!("{}_options", self.field)
    }
}

/// The keys among the fields the form writes: `author_id: AuthorId`
/// whose target `zeste add pages` found.
pub(super) fn keys<'a>(set: &'a PageSet) -> Vec<Key<'a>> {
    super::shown(set)
        .filter_map(|(name, ty)| {
            let bare = ty.trim_start_matches("Option<").trim_end_matches('>');
            let field = name.strip_suffix("_id")?;
            let model = bare.strip_suffix("Id")?;
            let target = set.keys.iter().find(|t| t.model == model)?;
            Some(Key {
                field: field.to_owned(),
                target,
                nullable: ty.starts_with("Option<"),
            })
        })
        .collect()
}

/// What the module writes for the keys: its imports, the template's
/// fields, their reads in `FormTemplate::new`, their names in the struct.
pub(super) fn module_parts(keys: &[Key]) -> [String; 4] {
    let mut imports: Vec<String> = keys
        .iter()
        .map(|k| format!("use {};\n", k.target.path))
        .collect();
    imports.sort();
    imports.dedup();
    if !keys.is_empty() {
        imports.push("use zeste::query::Query;\n".to_owned());
    }
    let fields = keys
        .iter()
        .map(|k| {
            format!(
                "    /// The {}s to choose among: (key, label).\n    pub {}: Vec<(String, String)>,\n",
                k.target.model.to_lowercase(),
                k.options()
            )
        })
        .collect();
    let reads = keys.iter().map(read).collect();
    let names = keys.iter().map(|k| format!(", {}", k.options())).collect();
    [imports.concat(), fields, reads, names]
}

/// A key's options read: every row of its target.
fn read(key: &Key) -> String {
    let label = match &key.target.label {
        Some(field) => format!("row.{field}.to_string()"),
        None => "zeste::pages::set::key_text(&row)".to_owned(),
    };
    format!(
        "        // Every {lower}: fine for some hundreds; past that, a select\n        \
         // filtered by another field, or a typeahead on the API's list.\n        \
         let {options} = page.ctx.db.all(&Query::<{model}>::new()).await?;\n        \
         let {options} = {options}\n            .into_iter()\n            \
         .map(|row| (zeste::pages::set::key_text(&row), {label}))\n            .collect();\n",
        lower = key.target.model.to_lowercase(),
        options = key.options(),
        model = key.target.model,
    )
}

/// A key's line in the form's template.
pub(super) fn form_line(key: &Key) -> String {
    format!(
        "  {{% call f::select(form, \"{field}\", \"{field}\", {options}, {empty}) %}}{{% endcall %}}\n",
        field = key.field,
        options = key.options(),
        empty = key.nullable,
    )
}
