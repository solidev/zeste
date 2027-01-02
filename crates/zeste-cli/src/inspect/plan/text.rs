//! The plan as the file a person edits (`Plan::to_text`: a comment above
//! each section, the tables grouped by domain, `# new` on what an update
//! found) and the file read back (`Plan::parse`), what it refuses said by
//! key.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::{
    DATABASES_COMMENT, DOMAINS_COMMENT, EXTENSIONS_COMMENT, OBJECTS_COMMENT, SKIP_COMMENT,
    TABLES_COMMENT,
};
use crate::Result;
use crate::inspect::api::ApiPlan;
use crate::inspect::text::{key, quoted};
use crate::inspect::{Plan, TablePlan};

impl TablePlan {
    /// The entry's value in `[tables]`: `"Struct"`, or an inline table.
    pub(super) fn to_text(&self) -> String {
        match (&self.domain, &self.m2m) {
            (None, None) => quoted(&self.model),
            _ => {
                let mut parts = vec![format!("model = {}", quoted(&self.model))];
                if let Some(domain) = &self.domain {
                    parts.push(format!("domain = {}", quoted(domain)));
                }
                if let Some(m2m) = &self.m2m {
                    parts.push(format!("m2m = {}", quoted(m2m)));
                }
                format!("{{ {} }}", parts.join(", "))
            }
        }
    }
}

impl Plan {
    /// The plan as the file a person edits.
    pub fn to_text(&self, header: &str, new: &BTreeSet<String>, gone: &[String]) -> String {
        let mut out = String::new();
        for line in header.lines() {
            let _ = writeln!(out, "# {line}");
        }
        let _ = writeln!(
            out,
            "# {} tables: {} to model, {} left out. Edit, then:\n\
             #   zeste inspect --apply <this file> [--new <folder>]\n",
            self.tables.len() + self.skip.len(),
            self.tables.len(),
            self.skip.len()
        );
        out.push_str(DOMAINS_COMMENT);
        out.push_str("[domains]\n");
        for (prefix, domain) in &self.domains {
            let _ = writeln!(out, "{} = {}", key(prefix), quoted(domain));
        }
        out.push_str(DATABASES_COMMENT);
        out.push_str("[databases]\n");
        for (domain, database) in &self.databases {
            let _ = writeln!(out, "{} = {}", key(domain), quoted(database));
        }
        out.push_str(EXTENSIONS_COMMENT);
        out.push_str("[extensions]\n");
        for (extension, domains) in &self.extensions {
            let list: Vec<String> = domains.iter().map(|d| quoted(d)).collect();
            let _ = writeln!(out, "{} = [{}]", key(extension), list.join(", "));
        }
        out.push_str(OBJECTS_COMMENT);
        out.push_str("[objects]\n");
        for (object, domain) in &self.objects {
            let _ = writeln!(out, "{} = {}", key(object), quoted(domain));
        }
        out.push_str(TABLES_COMMENT);
        out.push_str("[tables]\n");
        let mut by_domain: BTreeMap<&str, Vec<(&String, &TablePlan)>> = BTreeMap::new();
        for (table, plan) in &self.tables {
            by_domain
                .entry(self.domain_of(table))
                .or_default()
                .push((table, plan));
        }
        for (domain, tables) in by_domain {
            let _ = writeln!(out, "\n# {domain}: {} tables", tables.len());
            for (table, plan) in tables {
                let value = plan.to_text();
                let mark = match new.contains(table) {
                    true => "  # new",
                    false => "",
                };
                let _ = writeln!(out, "{} = {value}{mark}", key(table));
            }
        }
        out.push_str(SKIP_COMMENT);
        out.push_str("[skip]\n");
        for (table, why) in &self.skip {
            let mark = match new.contains(table) {
                true => "  # new",
                false => "",
            };
            let _ = writeln!(out, "{} = {}{mark}", key(table), quoted(why));
        }
        if let Some(api) = &self.api {
            out.push('\n');
            out.push_str(&api.to_text());
        }
        for table in gone {
            let _ = writeln!(out, "# gone from the database: {table}");
        }
        out
    }

    /// Reads a plan file: its sections in order (an error is the first
    /// found), then the `[api]`, then a table both modelled and left out.
    pub fn parse(text: &str) -> Result<Plan> {
        let document: toml_edit::DocumentMut = text.parse()?;
        let mut plan = Plan::default();
        if let Some(domains) = section(&document, "domains")? {
            plan.domains = texts(domains)?;
        }
        if let Some(databases) = section(&document, "databases")? {
            plan.databases = texts(databases)?;
        }
        if let Some(extensions) = section(&document, "extensions")? {
            for (name, domains) in extensions.iter() {
                plan.extensions
                    .insert(name.to_owned(), domain_list(name, domains)?);
            }
        }
        if let Some(objects) = section(&document, "objects")? {
            plan.objects = texts(objects)?;
        }
        if let Some(tables) = section(&document, "tables")? {
            for (name, value) in tables.iter() {
                plan.tables
                    .insert(name.to_owned(), table_entry(name, value)?);
            }
        }
        if let Some(skip) = section(&document, "skip")? {
            plan.skip = texts(skip)?;
        }
        plan.api = ApiPlan::parse(&document)?;
        for name in plan.tables.keys() {
            if plan.skip.contains_key(name) {
                return Err(format!("{name} is both in [tables] and in [skip]").into());
            }
        }
        Ok(plan)
    }
}

/// The section `name` of the file, if it has it.
fn section<'a>(
    document: &'a toml_edit::DocumentMut,
    name: &str,
) -> Result<Option<&'a toml_edit::Table>> {
    match document.get(name) {
        None => Ok(None),
        Some(item) => Ok(Some(
            item.as_table()
                .ok_or_else(|| format!("[{name}] is not a table"))?,
        )),
    }
}

/// A value that must be a text; `what` names it in the error.
fn text_of(item: &toml_edit::Item, what: &str) -> Result<String> {
    Ok(item
        .as_str()
        .ok_or_else(|| format!("{what}: a text is expected"))?
        .to_owned())
}

/// A section of texts: key → text.
fn texts(section: &toml_edit::Table) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for (key, value) in section.iter() {
        out.insert(key.to_owned(), text_of(value, key)?);
    }
    Ok(out)
}

/// An extension's list of domains.
fn domain_list(name: &str, domains: &toml_edit::Item) -> Result<Vec<String>> {
    let list = domains
        .as_array()
        .ok_or_else(|| format!("{name}: a list of domains is expected"))?;
    Ok(list
        .iter()
        .map(|d| {
            d.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("{name}: a list of domains is expected"))
        })
        .collect::<std::result::Result<Vec<_>, _>>()?)
}

/// An entry of `[tables]`: `"Struct"`, or `{ model = "Struct", domain =
/// "…", m2m = "Model.relation" }`, no other key.
fn table_entry(name: &str, value: &toml_edit::Item) -> Result<TablePlan> {
    if let Some(model) = value.as_str() {
        return Ok(TablePlan {
            model: model.to_owned(),
            domain: None,
            m2m: None,
        });
    }
    let inline = value
        .as_inline_table()
        .map(|t| t.clone().into_table())
        .or_else(|| value.as_table().cloned())
        .ok_or_else(|| format!("{name}: \"Struct\" or {{ model = \"Struct\", … }}"))?;
    let get = |k: &str| -> Result<Option<String>> {
        match inline.get(k) {
            None => Ok(None),
            Some(v) => Ok(Some(text_of(v, &format!("{name}.{k}"))?)),
        }
    };
    for (k, _) in inline.iter() {
        if !matches!(k, "model" | "domain" | "m2m") {
            return Err(format!("{name}: unknown key `{k}` (model, domain, m2m)").into());
        }
    }
    Ok(TablePlan {
        model: get("model")?.ok_or_else(|| format!("{name}: no model"))?,
        domain: get("domain")?,
        m2m: get("m2m")?,
    })
}
