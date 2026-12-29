//! The Rust type of a column, and what decides whether a table can be
//! modelled: its types (`scalar`, `rust_type`), a link table of a
//! many-to-many (`link_of`), the enumerated types (`enums`), and the typed
//! keys (`key_type`: `FamilyId`, `zeste::table_key!("…")`).
//!
//! Read by the plan's proposal and checks, and by what writes a model
//! (`model_source.rs`) and its serializers (`api/serializers.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use zeste_db::inspect::Inspected;
use zeste_db::migrations::{ColumnState, State, TableState};

use super::Plan;
use super::names::field;

/// A Rust type for a column, and what the derive needs to be told of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustType {
    /// The type, without `Option`.
    pub ty: String,
    /// What it needs imported.
    pub uses: Vec<&'static str>,
    /// `#[column(max_length = n)]`.
    pub max_length: Option<u32>,
    /// `#[column(sql = "…")]`, when the derive cannot tell the type from
    /// the Rust one.
    pub sql: Option<String>,
    /// A feature of zeste it needs.
    pub feature: Option<&'static str>,
}

/// A type the derive knows from the Rust one.
fn plain(ty: &str, uses: &[&'static str]) -> RustType {
    RustType {
        ty: ty.to_owned(),
        uses: uses.to_vec(),
        max_length: None,
        sql: None,
        feature: None,
    }
}

/// A type the derive is told the SQL of (`#[column(sql = "…")]`).
fn told(sql: &str, ty: &str, uses: &[&'static str]) -> RustType {
    RustType {
        sql: Some(sql.to_owned()),
        ..plain(ty, uses)
    }
}

/// The Rust type of a column of a type that is not an array: by its name,
/// or by its name's parameters.
fn scalar(sql: &str, enums: &BTreeSet<String>) -> Option<RustType> {
    Some(match sql {
        "bigint" => plain("i64", &[]),
        "integer" => plain("i32", &[]),
        "smallint" => plain("i16", &[]),
        "boolean" => plain("bool", &[]),
        "real" => plain("f32", &[]),
        "double precision" => plain("f64", &[]),
        "text" => plain("String", &[]),
        // Any JSON (`zeste::prelude::Json`), to type: the model says how.
        "jsonb" => plain("Json", &[]),
        "json" => told(sql, "Json", &[]),
        "date" => plain("Date", &["zeste::db::jiff::civil::Date"]),
        "timestamp with time zone" => plain("Timestamp", &["zeste::db::jiff::Timestamp"]),
        "timestamp without time zone" => plain("DateTime", &["zeste::db::jiff::civil::DateTime"]),
        "time without time zone" => plain("Time", &["zeste::db::jiff::civil::Time"]),
        "interval" => plain("Interval", &["zeste::db::types::Interval"]),
        "bytea" => plain("Bytes", &["zeste::db::types::Bytes"]),
        "inet" => told(sql, "Inet", &["zeste::db::types::Inet"]),
        "tsvector" => told(sql, "TsVector", &["zeste::db::types::TsVector"]),
        "uuid" => plain("Uuid", &["zeste::db::types::Uuid"]),
        "character varying" => told(sql, "String", &[]),
        _ => return parametrised(sql, enums),
    })
}

/// The types named with parameters (`character varying(30)`,
/// `numeric(14,3)`, `geography(Point,4326)`…), and the enumerated types.
fn parametrised(sql: &str, enums: &BTreeSet<String>) -> Option<RustType> {
    if let Some(n) = sql
        .strip_prefix("character varying(")
        .and_then(|r| r.strip_suffix(')'))
    {
        return Some(RustType {
            max_length: Some(n.parse().ok()?),
            ..plain("String", &[])
        });
    }
    if sql.starts_with("character(") {
        return Some(told(sql, "String", &[]));
    }
    if let Some(spec) = sql
        .strip_prefix("numeric(")
        .and_then(|r| r.strip_suffix(')'))
    {
        // A Decimal holds 28 digits.
        let precision: u32 = spec.split(',').next()?.trim().parse().ok()?;
        if precision > 28 {
            return None;
        }
        return Some(RustType {
            feature: Some("decimal"),
            ..told(sql, "Decimal", &["zeste::db::types::Decimal"])
        });
    }
    if sql == "vector" || sql.starts_with("vector(") {
        return Some(told(sql, "Vector", &["zeste::db::types::Vector"]));
    }
    if sql == "halfvec" || sql.starts_with("halfvec(") {
        return Some(told(sql, "HalfVec", &["zeste::db::types::HalfVec"]));
    }
    for kind in ["geography(", "geometry("] {
        if let Some(spec) = sql.strip_prefix(kind) {
            return Some(match spec.starts_with("Point,") || spec == "Point)" {
                true => told(sql, "Point", &["zeste::db::geo::Point"]),
                false => told(sql, "Shape", &["zeste::db::geo::Shape"]),
            });
        }
    }
    // A Rust enum of its labels (`#[derive(EnumType)]`, `enums.rs`).
    if enums.contains(sql) {
        return Some(plain(&super::enum_source::enum_name(sql), &[]));
    }
    None
}

/// The Rust type of a column of `sql` type, if zeste knows it.
pub fn rust_type(sql: &str, enums: &BTreeSet<String>) -> Option<RustType> {
    let Some(item) = sql.strip_suffix("[]") else {
        return scalar(sql, enums);
    };
    let inner = scalar(item, enums)?;
    // The derive writes `Vec<…>` of the types it knows as an array of them.
    let sql = inner.sql.as_ref().map(|_| sql.to_owned());
    Some(RustType {
        ty: format!("Vec<{}>", inner.ty),
        sql,
        ..inner
    })
}

/// The link tables of Django's many-to-many fields: a key, two keys to
/// other tables, the pair unique.
pub(super) fn link_of(table: &TableState) -> Option<(&ColumnState, &ColumnState)> {
    let [id, from, to] = table.columns.as_slice() else {
        return None;
    };
    let pair = [from.name.clone(), to.name.clone()];
    let unique = table.uniques.iter().any(|u| u.columns == pair);
    (id.primary_key
        && from.references.is_some()
        && to.references.is_some()
        && !from.nullable
        && !to.nullable
        && unique)
        .then_some((from, to))
}

/// The enumerated types of a state, by name.
pub(super) fn enums(state: &State) -> BTreeSet<String> {
    state.enums.iter().map(|e| e.name.clone()).collect()
}

/// Why a table cannot be modelled, if it cannot.
pub(super) fn cannot(inspected: &Inspected, table: &TableState) -> Option<String> {
    let mut why: Vec<String> = inspected
        .problems_of(&table.name)
        .into_iter()
        .map(|p| p.what.clone())
        .collect();
    let enums = enums(&inspected.state);
    for column in &table.columns {
        if let Err(e) = field(&column.name) {
            why.push(e);
        }
        if rust_type(&column.sql_type, &enums).is_none() {
            why.push(format!(
                "`{}` is of type {}, which zeste does not know",
                column.name, column.sql_type
            ));
        }
    }
    (!why.is_empty()).then(|| why.join("; "))
}

/// The primary key of a table of the database.
pub(super) fn key_of<'a>(state: &'a State, table: &str) -> Option<&'a str> {
    state
        .table(table)?
        .columns
        .iter()
        .find(|c| c.primary_key)
        .map(|c| c.name.as_str())
}

/// How a key column is typed in the code `inspect` writes.
pub(crate) struct KeyType {
    /// The field's type, without `Option`: `FamilyId`,
    /// `zeste::table_key!("users_user")`.
    pub ty: String,
    /// The alias it names, imported from the models crate of the domain.
    pub alias: Option<String>,
}

/// The raw types a key can be typed from.
pub(super) const KEY_TYPES: &[&str] = &["i64", "i32", "i16", "Uuid", "String"];

/// The typed key a column holds, when the code can type it: the model's
/// alias for its own key (`FamilyId`); for a key to a table modelled in
/// the same domain, written now, its alias; for a key to another modelled
/// table (another domain, or a model written before, which may not have
/// one), `zeste::table_key!(\"…\")`, the same type. `None`, the raw type,
/// for a key to a table no model has (`external`), to another column than
/// its key, or of another type than that key.
pub(crate) fn key_type(
    plan: &Plan,
    state: &State,
    table: &TableState,
    column: &ColumnState,
    raw: &str,
    have: &BTreeMap<String, PathBuf>,
) -> Option<KeyType> {
    if !KEY_TYPES.contains(&raw) {
        return None;
    }
    let raw_arg = match raw {
        "i64" => String::new(),
        other => format!(", {other}"),
    };
    if column.primary_key {
        let model = &plan.tables.get(&table.name)?.model;
        return Some(KeyType {
            ty: format!("{model}Id"),
            alias: None,
        });
    }
    let references = column.references.as_ref()?;
    let target = plan.tables.get(&references.table)?;
    let target_key = state
        .table(&references.table)?
        .columns
        .iter()
        .find(|c| c.primary_key)?;
    if target_key.name != references.column || target_key.sql_type != column.sql_type {
        return None;
    }
    let same_domain = plan.domain_of(&references.table) == plan.domain_of(&table.name);
    if same_domain && !have.contains_key(&references.table) {
        let alias = format!("{}Id", target.model);
        return Some(KeyType {
            ty: alias.clone(),
            alias: (references.table != table.name).then_some(alias),
        });
    }
    Some(KeyType {
        ty: format!("zeste::table_key!({:?}{raw_arg})", references.table),
        alias: None,
    })
}
