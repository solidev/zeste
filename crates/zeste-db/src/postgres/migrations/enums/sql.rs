//! The SQL of the operations on enumerated types, and of a column that
//! becomes one or stops being one.

use super::{EnumColumn, EnumState, LabelPlace};
use crate::postgres::migrations::diff::TO_COMPLETE;

fn quote(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

/// A label as an SQL literal.
fn literal(label: &str) -> String {
    format!("'{}'", label.replace('\'', "''"))
}

fn labels(labels: &[String]) -> String {
    labels
        .iter()
        .map(|l| literal(l))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `CREATE TYPE … AS ENUM (…)`.
pub(crate) fn create(state: &EnumState) -> String {
    format!(
        "CREATE TYPE {} AS ENUM ({});",
        quote(&state.name),
        labels(&state.labels)
    )
}

/// `DROP TYPE …`, once no column uses it.
pub(crate) fn drop(name: &str) -> String {
    format!("DROP TYPE {};", quote(name))
}

/// A label added in its place. Alone in its migration: PostgreSQL refuses
/// a label used in the transaction that added it.
pub(crate) fn add(name: &str, value: &str, place: &LabelPlace) -> String {
    let place = match place {
        LabelPlace::After(label) => format!("AFTER {}", literal(label)),
        LabelPlace::Before(label) => format!("BEFORE {}", literal(label)),
    };
    format!(
        "ALTER TYPE {} ADD VALUE {} {place};",
        quote(name),
        literal(value)
    )
}

/// A label renamed: the rows that hold it follow.
pub(crate) fn rename(name: &str, from: &str, to: &str) -> String {
    format!(
        "ALTER TYPE {} RENAME VALUE {} TO {};",
        quote(name),
        literal(from),
        literal(to)
    )
}

/// The type replaced by one with these labels: the old one renamed, the
/// new one created, every column converted (its default dropped then set
/// again: PostgreSQL does not convert it), the old one dropped. Marked to
/// complete: the tables are rewritten under a lock, and a row holding a
/// label removed makes it fail.
pub(crate) fn replace(
    name: &str,
    new_labels: &[String],
    removed: &[String],
    columns: &[EnumColumn],
) -> String {
    let old = format!("{name}__old");
    let tables: Vec<&str> = columns.iter().map(|c| c.table.as_str()).collect();
    let what = match removed.is_empty() {
        true => format!("the order of `{name}`'s labels changes"),
        false => format!("{} removed from `{name}`", labels(removed)),
    };
    let mut out = vec![format!(
        "{TO_COMPLETE}: {what}: the type is replaced, which rewrites {} under an exclusive lock, \
         and fails if a row still holds a label removed (`zeste dbcheck` says which). Change those \
         rows first (an UPDATE here), add any column of another domain using the type, then \
         remove this line.",
        match tables.is_empty() {
            true => "no table of this domain".to_owned(),
            false => tables.join(", "),
        }
    )];
    out.push(format!(
        "ALTER TYPE {} RENAME TO {};",
        quote(name),
        quote(&old)
    ));
    out.push(format!(
        "CREATE TYPE {} AS ENUM ({});",
        quote(name),
        labels(new_labels)
    ));
    for column in columns {
        out.extend(convert(column, name));
    }
    out.push(drop(&old));
    out.join("\n")
}

/// One column converted to the type `name` (its rows through their text).
fn convert(column: &EnumColumn, name: &str) -> Vec<String> {
    let alter = |what: String| {
        format!(
            "ALTER TABLE {} ALTER COLUMN {} {what};",
            quote(&column.table),
            quote(&column.column)
        )
    };
    let (text, to) = match column.array {
        true => ("text[]", format!("{}[]", quote(name))),
        false => ("text", quote(name)),
    };
    let mut out = Vec::new();
    if column.default.is_some() {
        out.push(alter("DROP DEFAULT".to_owned()));
    }
    out.push(alter(format!(
        "TYPE {to} USING {}::{text}::{to}",
        quote(&column.column)
    )));
    if let Some(default) = &column.default {
        out.push(alter(format!("SET DEFAULT {default}")));
    }
    out
}

/// A column whose type becomes an enumerated type, or stops being one:
/// through its text, its default dropped then set again. Into an
/// enumerated type, marked to complete: a row whose value is no label
/// makes it fail.
pub(crate) fn retype(
    table: &str,
    column: &str,
    sql_type: &str,
    into_enum: bool,
    default: Option<&str>,
) -> String {
    let alter = |what: String| {
        format!(
            "ALTER TABLE {} ALTER COLUMN {} {what};",
            quote(table),
            quote(column)
        )
    };
    let text = match sql_type.ends_with("[]") {
        true => "text[]",
        false => "text",
    };
    let mut out = Vec::new();
    if into_enum {
        out.push(format!(
            "{TO_COMPLETE}: {table}.{column} becomes {sql_type}, which rewrites {table} under an \
             exclusive lock, and fails if a row holds a value that is no label of it (`zeste \
             dbcheck` says which). Change those rows first, then remove this line."
        ));
    }
    if default.is_some() {
        out.push(alter("DROP DEFAULT".to_owned()));
    }
    out.push(alter(format!(
        "TYPE {sql_type} USING {}::{text}::{sql_type}",
        quote(column)
    )));
    if let Some(default) = default {
        out.push(alter(format!("SET DEFAULT {default}")));
    }
    out.join("\n")
}

/// A type declared as SQL (`Domain::object("TYPE", ..)`) that changed while
/// columns use it: dropping it would fail. Written as it was before, marked
/// to complete.
pub(crate) fn drop_used(kind: &str, name: &str) -> String {
    format!(
        "{TO_COMPLETE}: the {} `{name}` changed and columns use it: dropping it fails. An \
         enumerated type is derived (`#[derive(EnumType)]`), and its changes written by make; \
         or write the change yourself here (`ALTER TYPE … ADD VALUE …`), then remove this line \
         and the statements below.\nDROP {kind} {};",
        kind.to_lowercase(),
        quote(name)
    )
}
