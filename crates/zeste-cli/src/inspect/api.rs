//! The API `zeste inspect --apply` writes over the models: a resource per
//! model, every column read and written, for one rule.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use zeste_db::inspect::Inspected;
use zeste_db::migrations::TableState;

use super::Plan;
use super::text::{key, quoted};
use crate::{Result, RuleArg};

mod serializers;
mod test_file;
#[cfg(test)]
mod tests;
mod write;

pub use write::write;

/// The rules a plan can give its resources, and `none`.
const RULES: &[&str] = &["superuser", "staff", "authenticated", "anyone", "none"];

/// The `[api]` of a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiPlan {
    /// Who reads and writes: `superuser`, `staff`, `authenticated`,
    /// `anyone`; `none` writes no API.
    pub rule: String,
    /// The models without a resource, with why.
    pub skip: BTreeMap<String, String>,
}

/// Why a table cannot have a resource, if it cannot: a resource finds its
/// objects by a key that is an integer, a uuid or a text.
fn cannot(table: &TableState) -> Option<String> {
    let key = table.columns.iter().find(|c| c.primary_key)?;
    match key.sql_type.as_str() {
        "bigint" | "integer" | "smallint" | "uuid" | "text" => None,
        varchar if varchar.starts_with("character varying") => None,
        other => Some(format!(
            "its key is not an integer, a uuid nor a text ({other})"
        )),
    }
}

impl ApiPlan {
    /// The resources proposed: superusers read and write every model, but
    /// those whose key a resource cannot find its objects by.
    pub fn propose(plan: &Plan, inspected: &Inspected) -> ApiPlan {
        let skip = inspected
            .state
            .tables
            .iter()
            .filter(|t| plan.tables.contains_key(&t.name))
            .filter_map(|t| cannot(t).map(|why| (t.name.clone(), why)))
            .collect();
        ApiPlan {
            rule: "superuser".to_owned(),
            skip,
        }
    }

    /// The `[api]` section of the plan file, with its comments.
    pub fn to_text(&self) -> String {
        let mut out = String::from(
            "# The API: a resource per model (list, retrieve, create, update, delete) at\n\
             # /<domain>/<table without its prefix>, every column read and written, for:\n\
             # superuser, staff, authenticated or anyone. `none` writes no API.\n[api]\n",
        );
        let _ = writeln!(out, "rule = {}", quoted(&self.rule));
        out.push_str("\n# The models without a resource, with why.\n[api.skip]\n");
        for (table, why) in &self.skip {
            let _ = writeln!(out, "{} = {}", key(table), quoted(why));
        }
        out
    }

    /// The `[api]` of a plan file, `None` in a plan written before there was
    /// one; an unknown key refused.
    pub fn parse(document: &toml_edit::DocumentMut) -> Result<Option<ApiPlan>> {
        let Some(api) = document.get("api") else {
            return Ok(None);
        };
        let api = api.as_table().ok_or("[api] is not a table")?;
        let rule = api
            .get("rule")
            .and_then(|r| r.as_str())
            .ok_or("[api]: `rule` is missing")?
            .to_owned();
        let mut skip = BTreeMap::new();
        if let Some(skipped) = api.get("skip") {
            let skipped = skipped.as_table().ok_or("[api.skip] is not a table")?;
            for (table, why) in skipped.iter() {
                let why = why
                    .as_str()
                    .ok_or_else(|| format!("[api.skip] {table}: a text is expected"))?;
                skip.insert(table.to_owned(), why.to_owned());
            }
        }
        for (key, _) in api.iter() {
            if !matches!(key, "rule" | "skip") {
                return Err(format!("[api]: unknown key `{key}` (rule, skip)").into());
            }
        }
        Ok(Some(ApiPlan { rule, skip }))
    }

    /// Mine made again: my rule and my skips, those of the new tables.
    pub fn update(&self, fresh: &ApiPlan, new: &BTreeSet<String>, plan: &Plan) -> ApiPlan {
        let mut skip: BTreeMap<String, String> = self
            .skip
            .iter()
            .filter(|(table, _)| plan.tables.contains_key(*table))
            .map(|(t, w)| (t.clone(), w.clone()))
            .collect();
        for (table, why) in &fresh.skip {
            if new.contains(table) {
                skip.insert(table.clone(), why.clone());
            }
        }
        ApiPlan {
            rule: self.rule.clone(),
            skip,
        }
    }

    /// What `--apply` refuses of the `[api]`: an unknown rule, a skip of a
    /// table not modelled, a model no resource can be written for.
    pub fn check(&self, plan: &Plan, inspected: &Inspected) -> Vec<String> {
        let mut errors = Vec::new();
        if !RULES.contains(&self.rule.as_str()) {
            errors.push(format!(
                "[api]: `{}` is not a rule ({})",
                self.rule,
                RULES.join(", ")
            ));
        }
        for table in self.skip.keys() {
            if !plan.tables.contains_key(table) {
                errors.push(format!("[api.skip] {table}: not a table modelled"));
            }
        }
        if self.rule != "none" {
            for table in &inspected.state.tables {
                if plan.tables.contains_key(&table.name)
                    && !self.skip.contains_key(&table.name)
                    && let Some(why) = cannot(table)
                {
                    errors.push(format!(
                        "{}: no resource can be written, {why}: put it in [api.skip]",
                        table.name
                    ));
                }
            }
        }
        errors
    }

    /// The rule as `zeste add resource` takes it; `None` for `none`.
    fn rule(&self) -> Option<RuleArg> {
        Some(match self.rule.as_str() {
            "superuser" => RuleArg::Superuser,
            "staff" => RuleArg::Staff,
            "authenticated" => RuleArg::Authenticated,
            "anyone" => RuleArg::Anyone,
            _ => return None,
        })
    }
}

/// A resource, as the test of the API knows it.
struct Written {
    path: String,
    key: String,
    /// The database gives the key: a create does not send it.
    identity: bool,
    generated: Vec<String>,
}
