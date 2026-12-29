//! A table's constraints as the struct's attributes: `#[unique(…)]` (a
//! constraint, or a unique index on columns, partial or not),
//! `#[index(…)]` (a pgvector index as `hnsw(..)`/`ivfflat(..)`), `#[check(…)]`.
//!
//! Each unique is a variant of the model's `<Model>Unique`, named from its
//! columns: two of the same columns (a constraint and a partial index)
//! would have one name, so the later is given its own, `variant = …`,
//! from its index's name.

use std::collections::BTreeSet;

use zeste_db::migrations::{ColumnState, TableState};

use super::vector_index::vector_index;
use crate::Result;
use crate::inspect::names::field;

/// The attributes, in that order: uniques, unique indexes on columns,
/// other indexes, conditions.
pub(super) fn constraint_attrs(table: &TableState) -> Result<Vec<String>> {
    let mut variants = Variants::of(&table.columns);
    let mut attrs = Vec::new();
    for unique in &table.uniques {
        let mut parts = vec![
            format!("name = {:?}", unique.name),
            format!("on({})", fields(&unique.columns)?),
        ];
        if unique.nulls_not_distinct {
            parts.push("nulls_not_distinct".to_owned());
        }
        parts.extend(variants.take(&unique.columns, &unique.name));
        attrs.push(format!("#[unique({})]", parts.join(", ")));
    }
    for index in table.indexes.iter().filter(|i| i.unique && i.sql.is_none()) {
        let mut parts = vec![
            format!("name = {:?}", index.name),
            format!("on({})", fields(&index.columns)?),
            "index".to_owned(),
        ];
        if let Some(condition) = &index.condition {
            parts.push(format!("where = {condition:?}"));
        }
        parts.extend(variants.take(&index.columns, &index.name));
        attrs.push(format!("#[unique({})]", parts.join(", ")));
    }
    for index in table
        .indexes
        .iter()
        .filter(|i| !i.unique || i.sql.is_some())
    {
        let mut parts = vec![format!("name = {:?}", index.name)];
        let vector = index.sql.as_deref().filter(|_| !index.unique);
        match &index.sql {
            Some(_) if let Some(declared) = vector.and_then(vector_index) => parts.extend(declared),
            Some(sql) => {
                if index.unique {
                    parts.push("unique".to_owned());
                }
                parts.push(format!("sql = {sql:?}"));
            }
            None => parts.push(format!("on({})", fields(&index.columns)?)),
        }
        attrs.push(format!("#[index({})]", parts.join(", ")));
    }
    for check in &table.checks {
        attrs.push(format!(
            "#[check(name = {:?}, sql = {:?})]",
            check.name, check.sql
        ));
    }
    Ok(attrs)
}

/// Whether the table has an index written as `hnsw(..)` or `ivfflat(..)`:
/// zeste's feature `vector` is needed.
pub(super) fn has_vector_index(table: &TableState) -> bool {
    let sql = table.indexes.iter().filter(|i| !i.unique);
    sql.filter_map(|i| i.sql.as_deref())
        .any(|sql| vector_index(sql).is_some())
}

/// The variants of the model's uniques taken so far: the key's and the
/// unique columns' first, as the derive names them.
struct Variants(BTreeSet<String>);

impl Variants {
    fn of(columns: &[ColumnState]) -> Variants {
        let taken = columns
            .iter()
            .filter(|c| c.primary_key || c.unique.is_some())
            .map(|c| camel(std::slice::from_ref(&c.name)))
            .collect();
        Variants(taken)
    }

    /// `variant = …` when the columns' name is taken: the index's name,
    /// camel-cased.
    fn take(&mut self, columns: &[String], name: &str) -> Option<String> {
        let variant = camel(columns);
        if self.0.insert(variant) {
            return None;
        }
        let own = camel(&[name.to_owned()]);
        self.0.insert(own.clone());
        Some(format!("variant = {own}"))
    }
}

/// `storage_id, kind` as the derive names its variant: `StorageIdKind`.
fn camel(columns: &[String]) -> String {
    columns
        .iter()
        .flat_map(|c| c.split('_'))
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect()
}

/// The fields of columns, `a, b`, as `on(…)` lists them.
fn fields(columns: &[String]) -> Result<String> {
    Ok(columns
        .iter()
        .map(|c| field(c))
        .collect::<std::result::Result<Vec<_>, _>>()?
        .join(", "))
}

#[cfg(test)]
mod tests;
