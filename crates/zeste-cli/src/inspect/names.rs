//! The names a table's parts take in Rust: its prefix and the domain it
//! proposes, the model's name (`bill_item` → `BillItem`), a column's field
//! (`r#type`), a model's module (`bill_item`, `type_`).
//!
//! Read by the plan (`plan.rs`) when it proposes, by the checks of an apply
//! and by what writes the models and their resources.

use super::Plan;

/// The prefix of a table: what comes before its first `_` (a leading `_`
/// is part of it), and the rest.
pub fn prefix(table: &str) -> (&str, &str) {
    let start = table.len() - table.trim_start_matches('_').len();
    match table[start..].find('_') {
        Some(at) => (&table[..start + at], &table[start + at + 1..]),
        None => (table, table),
    }
}

/// The domain a prefix proposes: `_shop` → `shop`, `my_app` → `my-app`.
pub(super) fn default_domain(prefix: &str) -> String {
    prefix.trim_matches('_').replace('_', "-").to_lowercase()
}

/// `processorlogentry` → `Processorlogentry`, `bill_item` → `BillItem`.
pub fn camel(rest: &str) -> String {
    let mut out = String::new();
    for word in rest.split('_').filter(|w| !w.is_empty()) {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, 'T');
    }
    out
}

/// Rust's keywords, strict and reserved: a field `r#type`, a module
/// `type_`.
const KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for",
    "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
    "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
    "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "typeof", "unsized", "virtual", "yield", "try", "gen",
];

/// A column's name as a Rust field: `r#type` for a keyword.
pub(super) fn field(name: &str) -> std::result::Result<String, String> {
    let valid = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !valid || matches!(name, "self" | "super" | "crate" | "_") {
        return Err(format!(
            "the column `{name}` is not a Rust field's name (the field is the column)"
        ));
    }
    Ok(match KEYWORDS.contains(&name) {
        true => format!("r#{name}"),
        false => name.to_owned(),
    })
}

/// A table's name after its prefix, as a module: `bill_item`.
pub(super) fn module_name(rest: &str) -> String {
    let mut out: String = rest
        .chars()
        .map(|c| match c.is_ascii_alphanumeric() {
            true => c.to_ascii_lowercase(),
            false => '_',
        })
        .collect();
    if out.starts_with(|c: char| c.is_ascii_digit()) || out.is_empty() {
        out.insert_str(0, "t_");
    }
    if KEYWORDS.contains(&out.as_str()) || out == "lib" {
        out.push('_');
    }
    out
}

/// The file (or the folder, for a resource) of a table of the plan: its
/// name after its prefix, or its whole name when another table of its
/// domain would have the same (`bank_source` and `newsfeed_source`, both
/// `source`).
pub(super) fn module_of(plan: &Plan, table: &str) -> String {
    let short = module_name(prefix(table).1);
    let domain = plan.domain_of(table);
    let shared = plan.tables.keys().any(|other| {
        other != table && plan.domain_of(other) == domain && module_name(prefix(other).1) == short
    });
    match shared {
        true => module_name(table),
        false => short,
    }
}
