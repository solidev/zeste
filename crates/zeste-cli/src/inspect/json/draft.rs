//! The Rust a [`Shape`] is written as: `#[zeste::json]` structs, the
//! column's first, then the nested ones.

use std::fmt::Write as _;

use super::shape::Shape;
use crate::inspect::names::camel as model_name;

/// The draft of the column's type: its structs, and how to use them.
pub(super) fn draft(table: &str, column: &str, shape: &Shape, rows: usize) -> String {
    let name = model_name(&format!("{table}_{column}"));
    let mut structs = Vec::new();
    let ty = rust_type(&name, shape, &mut structs);
    let mut out = format!(
        "// A draft of what `{table}.{column}` holds, from {rows} rows: edit it, then\n\
         // `pub {column}: Json<{ty}>` in the model. `zeste dbcheck` reads every row as it.\n"
    );
    for text in structs {
        out.push('\n');
        out.push_str(&text);
    }
    out
}

/// The Rust type of the values `shape` saw, the structs it needs pushed
/// to `structs` (named after `name`).
fn rust_type(name: &str, shape: &Shape, structs: &mut Vec<String>) -> String {
    let ty = match () {
        _ if shape.kinds() > 1 => "Json".to_owned(),
        _ if shape.objects > 0 && shape.is_map() => {
            let values = merged(shape);
            format!(
                "BTreeMap<String, {}>",
                rust_type(&format!("{name}Value"), &values, structs)
            )
        }
        _ if shape.objects > 0 => {
            structs.push(String::new());
            let at = structs.len() - 1;
            structs[at] = struct_text(name, shape, structs);
            name.to_owned()
        }
        _ if shape.lists > 0 => match &shape.items {
            Some(items) if items.seen > 0 => {
                format!("Vec<{}>", rust_type(&format!("{name}Item"), items, structs))
            }
            _ => "Vec<Json>".to_owned(),
        },
        _ if shape.texts > 0 => "String".to_owned(),
        _ if shape.floats > 0 => "f64".to_owned(),
        _ if shape.integers > 0 && shape.widest > i32::MAX as u64 => "i64".to_owned(),
        _ if shape.integers > 0 => "i64".to_owned(),
        _ if shape.bools > 0 => "bool".to_owned(),
        _ => "Json".to_owned(),
    };
    match shape.nulls > 0 && ty != "Json" {
        true => format!("Option<{ty}>"),
        false => ty,
    }
}

/// The values of a map's keys, merged into one shape.
fn merged(shape: &Shape) -> Shape {
    let mut out = Shape::default();
    for value in shape.keys.values() {
        out.seen += value.seen;
        out.nulls += value.nulls;
        out.bools += value.bools;
        out.integers += value.integers;
        out.widest = out.widest.max(value.widest);
        out.floats += value.floats;
        out.texts += value.texts;
        out.lists += value.lists;
        out.objects += value.objects;
    }
    out
}

/// A struct of the keys of `shape`'s objects.
fn struct_text(name: &str, shape: &Shape, structs: &mut Vec<String>) -> String {
    let mut text = format!(
        "/// Seen in {} values.\n#[zeste::json]\n#[derive(Debug, Clone, Default, PartialEq)]\npub struct {name} {{\n",
        shape.objects
    );
    for (key, value) in &shape.keys {
        let field = field_name(key);
        let mut ty = rust_type(&format!("{name}{}", model_name(&field)), value, structs);
        if value.seen < shape.objects && !ty.starts_with("Option<") {
            ty = format!("Option<{ty}>");
        }
        let _ = writeln!(
            text,
            "    /// In {} of {} values.",
            value.seen, shape.objects
        );
        if field != *key {
            let _ = writeln!(text, "    #[serde(rename = {key:?})]");
        }
        let _ = writeln!(text, "    pub {field}: {ty},");
    }
    text.push_str("}\n");
    text
}

/// A key as a Rust field's name: snake case, a keyword raw.
fn field_name(key: &str) -> String {
    let mut out = String::new();
    for (i, c) in key.chars().enumerate() {
        match c {
            'A'..='Z' => {
                if i > 0 && !out.ends_with('_') {
                    out.push('_');
                }
                out.push(c.to_ascii_lowercase());
            }
            'a'..='z' | '0'..='9' | '_' => out.push(c),
            _ => out.push('_'),
        }
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    match syn_keyword(&out) {
        true => format!("r#{out}"),
        false => out,
    }
}

/// A Rust keyword.
fn syn_keyword(word: &str) -> bool {
    const KEYWORDS: [&str; 20] = [
        "type", "match", "ref", "self", "struct", "enum", "fn", "for", "if", "impl", "in", "let",
        "loop", "mod", "move", "mut", "pub", "return", "use", "where",
    ];
    KEYWORDS.contains(&word)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::shape::Shape;
    use super::draft;

    #[test]
    fn a_draft_has_a_field_per_key_and_option_where_rows_lack_it() {
        let mut shape = Shape::default();
        shape
            .add(&json!({"billitems_6m": 3, "storages": [1, 2], "note": "x", "Kind": {"a": true}}));
        shape.add(&json!({"billitems_6m": 4, "storages": []}));
        let text = draft("sales_mapping", "stats", &shape, 2);
        assert!(text.contains("pub struct SalesMappingStats {"), "{text}");
        assert!(text.contains("    pub billitems_6m: i64,"), "{text}");
        assert!(text.contains("    pub storages: Vec<i64>,"), "{text}");
        assert!(text.contains("    pub note: Option<String>,"), "{text}");
        assert!(
            text.contains(
                "    #[serde(rename = \"Kind\")]\n    pub kind: Option<SalesMappingStatsKind>,"
            ),
            "{text}"
        );
        assert!(
            text.contains("pub struct SalesMappingStatsKind {\n"),
            "{text}"
        );
        assert!(
            text.contains("`pub stats: Json<SalesMappingStats>`"),
            "{text}"
        );
    }

    #[test]
    fn many_keys_alike_are_a_map() {
        let mut shape = Shape::default();
        let prices: serde_json::Map<String, serde_json::Value> = (0..15)
            .map(|i| (format!("prix{i}"), json!("1,5")))
            .collect();
        shape.add(&serde_json::Value::Object(prices));
        let text = draft("tarifs_line", "price_data", &shape, 1);
        assert!(
            text.contains("`pub price_data: Json<BTreeMap<String, String>>`"),
            "{text}"
        );
    }
}
