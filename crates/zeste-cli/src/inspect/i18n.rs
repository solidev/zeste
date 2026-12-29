//! Columns that look like one translated field (`title_fr`, `title_en`,
//! `title_es`: django-modeltranslation's): `zeste inspect` proposes
//! `#[i18n]` for them, in the plan's header and above the fields it
//! writes. It writes the columns as they are: a translated field is the
//! person's choice (zeste's feature `i18n`, the languages of the
//! workspace), and its columns are the same either way.

use zeste_db::migrations::{ColumnState, TableState};

/// Columns of one base and several languages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Group {
    /// `title`.
    pub(super) base: String,
    /// `title_fr`, `title_en`…, in the table's order.
    pub(super) columns: Vec<String>,
}

impl Group {
    /// What the plan's header and the model's comment say.
    pub(super) fn hint(&self) -> String {
        format!(
            "{} could be one translated field: `#[i18n] {}` (zeste's feature `i18n`; the book, \
             \"Translated fields\")",
            self.columns.join(", "),
            self.base
        )
    }
}

/// A language code at the end of a column's name: `fr`, `pt_br`.
fn split(name: &str) -> Option<(&str, &str)> {
    let lower = |s: &str| s.len() == 2 && s.bytes().all(|b| b.is_ascii_lowercase());
    if let Some((rest, region)) = name.rsplit_once('_')
        && lower(region)
        && let Some((base, lang)) = rest.rsplit_once('_')
        && lower(lang)
        && !base.is_empty()
    {
        return Some((base, &name[base.len() + 1..]));
    }
    let (base, lang) = name.rsplit_once('_')?;
    (lower(lang) && !base.is_empty()).then_some((base, lang))
}

/// The groups of `table`: two columns or more of one base, each a code,
/// of one SQL type, no column of the base's own name, no key nor
/// default among them, at most one not null (the master's).
pub(super) fn groups(table: &TableState) -> Vec<Group> {
    let mut out: Vec<(String, Vec<&ColumnState>)> = Vec::new();
    for column in &table.columns {
        let Some((base, _)) = split(&column.name) else {
            continue;
        };
        match out.iter_mut().find(|(b, _)| b == base) {
            Some((_, columns)) => columns.push(column),
            None => out.push((base.to_owned(), vec![column])),
        }
    }
    out.into_iter()
        .filter(|(base, columns)| translated(table, base, columns))
        .map(|(base, columns)| Group {
            base,
            columns: columns.iter().map(|c| c.name.clone()).collect(),
        })
        .collect()
}

/// Do these columns read as one translated field?
fn translated(table: &TableState, base: &str, columns: &[&ColumnState]) -> bool {
    let plain = |c: &&ColumnState| {
        !c.primary_key && c.references.is_none() && c.default.is_none() && c.unique.is_none()
    };
    columns.len() >= 2
        && !table.columns.iter().any(|c| c.name == base)
        && columns.iter().all(|c| c.sql_type == columns[0].sql_type)
        && columns.iter().all(plain)
        && columns.iter().filter(|c| !c.nullable).count() <= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str, sql_type: &str, nullable: bool) -> serde_json::Value {
        serde_json::json!({ "name": name, "sql_type": sql_type, "nullable": nullable })
    }

    #[test]
    fn columns_of_one_base_and_several_languages() {
        let text = "character varying(100)";
        let table: TableState = serde_json::from_value(serde_json::json!({
            "name": "catalog_article",
            "columns": [
                column("id", "bigint", false),
                column("title_fr", text, false),
                column("title_en", text, true),
                column("title_pt_br", text, true),
                column("body_fr", "text", true),
                column("body_en", "integer", true),
                column("code_fr", text, false),
                column("code_en", text, false),
                column("name_fr", text, true),
                column("name", text, true),
            ],
        }))
        .unwrap();
        let groups = groups(&table);
        assert_eq!(
            groups,
            [Group {
                base: "title".to_owned(),
                columns: vec!["title_fr".into(), "title_en".into(), "title_pt_br".into()],
            }]
        );
        assert_eq!(
            groups[0].hint(),
            "title_fr, title_en, title_pt_br could be one translated field: `#[i18n] title` \
             (zeste's feature `i18n`; the book, \"Translated fields\")"
        );
    }
}
