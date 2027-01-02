//! A model's source, from its table: the struct's attributes (`#[model]`,
//! `#[m2m]`, `#[unique]`, `#[index]`, `#[check]`), its fields with their
//! `#[column]` and `#[fk]` (`fk_args`, `reverse_name`), and the `use`
//! lines they need.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;

use zeste_db::inspect::Inspected;
use zeste_db::migrations::{ColumnState, TableState};

use super::Plan;
use super::names::field;
use super::text::group_uses;
use super::types::{KEY_TYPES, RustType, key_type, link_of, rust_type};
use crate::Result;

mod constraints;
mod keys;
mod vector_index;

use constraints::{constraint_attrs, has_vector_index};
use keys::fk_args;

/// A model's file, and whether it needs zeste's feature `decimal`, or
/// `vector` (a pgvector index).
pub(super) struct Source {
    pub(super) text: String,
    pub(super) decimal: bool,
    pub(super) vector: bool,
}

/// The struct of a table: its attributes, its fields, then the text
/// around them (the `use` lines the types and the relations need, the
/// derives).
pub(super) fn model_source(
    plan: &Plan,
    inspected: &Inspected,
    table: &TableState,
    domain: &str,
    enums: &BTreeSet<String>,
    have: &BTreeMap<String, PathBuf>,
) -> Result<Source> {
    let mut writing = Writing {
        plan,
        inspected,
        table,
        domain,
        enums,
        have,
        model: &plan.tables[&table.name].model,
        uses: BTreeSet::new(),
        referred: BTreeSet::new(),
        aliases: BTreeSet::new(),
        decimal: false,
    };
    let mut attrs = vec![writing.model_attr()?];
    attrs.extend(writing.m2m_attrs());
    attrs.extend(constraint_attrs(table)?);
    let column_names: BTreeSet<&str> = table.columns.iter().map(|c| c.name.as_str()).collect();
    let mut body = String::new();
    let groups = super::i18n::groups(table);
    for column in &table.columns {
        // A translated field proposed, above its first column.
        if let Some(group) = groups.iter().find(|g| g.columns[0] == column.name) {
            let _ = writeln!(body, "    // zeste inspect: {}.", group.hint());
        }
        body.push_str(&writing.field(column, &column_names)?);
    }
    let decimal = writing.decimal;
    Ok(Source {
        text: writing.text(&attrs, &body),
        decimal,
        vector: has_vector_index(table),
    })
}

/// A model being written: what it reads, and what its fields gather as
/// they are written (the imports, the models of the crate named).
struct Writing<'a> {
    plan: &'a Plan,
    inspected: &'a Inspected,
    table: &'a TableState,
    domain: &'a str,
    enums: &'a BTreeSet<String>,
    have: &'a BTreeMap<String, PathBuf>,
    /// The struct's name.
    model: &'a str,
    uses: BTreeSet<&'static str>,
    /// The models of the crate this one names.
    referred: BTreeSet<String>,
    /// The key aliases of the crate's other models it names.
    aliases: BTreeSet<String>,
    /// A field is a `Decimal`: zeste's feature `decimal` is needed.
    decimal: bool,
}

impl Writing<'_> {
    /// `#[model(table = …, pk = …, key = …, tree = …)]`.
    fn model_attr(&self) -> Result<String> {
        let (table, enums) = (self.table, self.enums);
        let key = table
            .columns
            .iter()
            .find(|c| c.primary_key)
            .ok_or_else(|| format!("{}: no primary key", table.name))?;
        let mut model = format!("table = {:?}", table.name);
        if key.name != "id" {
            let _ = write!(model, ", pk = {:?}", key.name);
        }
        let database = self.plan.database_of(self.domain);
        if database != super::databases::DEFAULT {
            let _ = write!(model, ", database = {database:?}");
        }
        if key.manual_key {
            model.push_str(", manual_key");
        }
        if let Some(name) = &key.key_name {
            let _ = write!(model, ", key_name = {name:?}");
        }
        // The key is typed: its alias holds the raw type, an `i64` unless said.
        if let Some(raw) = rust_type(&key.sql_type, enums).map(|r| r.ty)
            && KEY_TYPES.contains(&raw.as_str())
            && raw != "i64"
        {
            let _ = write!(model, ", key = {raw}");
        }
        // A key to the table itself, `parent_id`: a tree (`descendants`,
        // `ancestors`), as django-tree-queries' `TreeNode` and mptt's are.
        if table.columns.iter().any(|c| {
            c.name == "parent_id"
                && c.references
                    .as_ref()
                    .is_some_and(|r| r.table == table.name && r.column == key.name)
        }) {
            model.push_str(", tree = \"parent_id\"");
        }
        Ok(format!("#[model({model})]"))
    }

    /// The m2m relations this model carries: the link tables of the plan
    /// whose `m2m` names it, in its domain.
    fn m2m_attrs(&mut self) -> Vec<String> {
        let plan = self.plan;
        let mut attrs = Vec::new();
        for (link, link_entry) in &plan.tables {
            let Some(m2m) = &link_entry.m2m else {
                continue;
            };
            let Some((owner, relation)) = m2m.split_once('.') else {
                continue;
            };
            if owner != self.model || plan.domain_of(link) != self.domain {
                continue;
            }
            let Some((from, to)) = self.inspected.state.table(link).and_then(link_of) else {
                continue;
            };
            let target = &plan.tables[&to.references.as_ref().unwrap().table].model;
            self.referred.insert(target.clone());
            attrs.push(format!(
                "#[m2m(name = {relation}, model = {target}, through = {link:?}, from = {:?}, to = {:?})]",
                from.name, to.name
            ));
        }
        attrs
    }

    /// A column of an enumerated type names its enum: the crate's own, or
    /// the models crate of the domain the plan gives the type.
    fn enum_use(&mut self, column: &ColumnState) {
        let sql = column
            .sql_type
            .strip_suffix("[]")
            .unwrap_or(&column.sql_type);
        if !self.enums.contains(sql) {
            return;
        }
        let name = super::enum_source::enum_name(sql);
        match self.plan.objects.get(sql) {
            Some(domain) if domain != self.domain => {
                let krate = crate::names::ident(&crate::names::krate(domain, "models"));
                // The tool runs once: an import named at run time.
                let path: &'static str = Box::leak(format!("{krate}::{name}").into_boxed_str());
                self.uses.insert(path);
            }
            _ => {
                self.referred.insert(name);
            }
        }
    }

    /// A field: its doc (the column's comment), `#[column(…)]`, `#[fk(…)]`
    /// and its line, its type gathering the imports and the models named.
    fn field(&mut self, column: &ColumnState, column_names: &BTreeSet<&str>) -> Result<String> {
        let (plan, table) = (self.plan, self.table);
        let mut body = String::new();
        let rust = rust_type(&column.sql_type, self.enums)
            .ok_or_else(|| format!("{}.{}: unknown type", table.name, column.name))?;
        // The column's comment in the database is the field's doc comment.
        if let Some(comment) = self
            .inspected
            .comments
            .get(&(table.name.clone(), column.name.clone()))
        {
            for line in comment.lines() {
                let _ = writeln!(body, "    /// {}", line.trim_end());
            }
        }
        if rust.ty == "Json" {
            let _ = writeln!(body, "{JSON_COMMENT}");
        }
        self.uses.extend(rust.uses.iter().copied());
        self.enum_use(column);
        self.decimal |= rust.feature == Some("decimal");
        let parts = column_parts(column, &rust);
        if !parts.is_empty() {
            let _ = writeln!(body, "    #[column({})]", parts.join(", "));
        }
        if let Some(references) = &column.references {
            let args = fk_args(
                plan,
                &self.inspected.state,
                table,
                column,
                references,
                self.domain,
                column_names,
            );
            if !args.starts_with("table = ") {
                self.referred
                    .insert(plan.tables[&references.table].model.clone());
            }
            let _ = writeln!(body, "    #[fk({args})]");
        }
        let typed = key_type(
            plan,
            &self.inspected.state,
            table,
            column,
            &rust.ty,
            self.have,
        );
        if let Some(alias) = typed.as_ref().and_then(|t| t.alias.clone()) {
            self.aliases.insert(alias);
        }
        let ty = typed.map_or_else(|| rust.ty.clone(), |t| t.ty);
        let ty = match column.nullable {
            true => format!("Option<{ty}>"),
            false => ty,
        };
        let _ = writeln!(body, "    pub {}: {ty},", field(&column.name)?);
        Ok(body)
    }

    /// The file: its doc, its `use` lines, the derives, the attributes and
    /// the struct around its fields.
    fn text(mut self, attrs: &[String], body: &str) -> String {
        let table = self.table;
        let mut text = format!("//! `{}`.\n\nuse zeste::prelude::*;\n", table.name);
        for line in group_uses(&self.uses) {
            let _ = writeln!(text, "{line}");
        }
        self.referred.remove(self.model);
        self.referred.extend(std::mem::take(&mut self.aliases));
        match self.referred.len() {
            0 => {}
            1 => {
                let _ = writeln!(text, "use crate::{};", self.referred.iter().next().unwrap());
            }
            _ => {
                let list: Vec<&str> = self.referred.iter().map(String::as_str).collect();
                let _ = writeln!(text, "use crate::{{{}}};", list.join(", "));
            }
        }
        // `Default` when every field has one: a test writes a row with only the
        // values it cares about (`Storage { cvva: "AD1".into(), ..Default::default() }`).
        let defaults = table.columns.iter().all(|c| {
            c.nullable || rust_type(&c.sql_type, self.enums).is_some_and(|r| r.ty != "Inet")
        });
        let derives = if defaults {
            "Debug, Clone, Default, Model"
        } else {
            "Debug, Clone, Model"
        };
        let _ = write!(text, "\n#[derive({derives})]\n");
        // Two indexes that share a column repeat a word: clippy takes it
        // for a mistake.
        let lists = |a: &&String| a.contains("on(") && !a.starts_with("#[check");
        if attrs.iter().filter(lists).count() > 1 {
            text.push_str("#[allow(clippy::duplicated_attributes)]\n");
        }
        for attr in attrs {
            let _ = writeln!(text, "{attr}");
        }
        let _ = write!(text, "pub struct {} {{\n{body}}}\n", self.model);
        text
    }
}

/// What a JSON column is written with: how to type it.
const JSON_COMMENT: &str = "    // any JSON: type it, Json<T> with #[zeste::json] on T (zeste inspect json TABLE.COLUMN drafts T)";

/// What `#[column(…)]` says of a column: its length, its SQL type when
/// the Rust one does not tell it, its default, generated and unique.
fn column_parts(column: &ColumnState, rust: &RustType) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(n) = rust.max_length {
        parts.push(format!("max_length = {n}"));
    }
    if let Some(sql) = &rust.sql {
        parts.push(format!("sql = {sql:?}"));
    }
    if let Some(default) = &column.default {
        parts.push(format!("db_default = {default:?}"));
    }
    if let Some(generated) = &column.generated {
        parts.push(format!("generated = {generated:?}"));
    }
    if let Some(unique) = &column.unique {
        parts.push(format!("unique = {unique:?}"));
    }
    parts
}
