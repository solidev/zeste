//! The deletion rules of an application whose database does not hold them
//! (Django's: every key `NO ACTION`, `on_delete` in Python), read from a
//! rules file (`inspect --apply plan.toml --rules rules.json`).
//!
//! The file is written by the old application itself: for Django, the
//! script of zeste's `tools/django/on_delete_rules.py` (also in the book,
//! chapter Django), run in `manage.py shell`. It is a JSON list of
//! `[table, column, target table, target column, rule]`, one per foreign
//! key, the rule being Django's name for it (`CASCADE`, `SET_NULL`,
//! `PROTECT`, …).
//!
//! Inspect uses it for the keys whose rule the database does not say:
//!
//! - a model's key is written `on_delete = <rule>, in_code`: the database
//!   key stays as it is, zeste's deletion does the rule;
//! - in the models kept from an earlier apply, the `#[fk(..)]` attributes
//!   are rewritten the same way (`rules_on_kept`, with `rewrite_keys`);
//! - the foreign tables ([`super::foreign`]) take their keys' rules from
//!   it.
//!
//! A key whose rule is the database's (`ON DELETE CASCADE`) keeps it: the
//! file is not asked.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::Plan;
use crate::Result;

/// The script that writes the file, for the error that says how to get one.
pub const SCRIPT: &str =
    "tools/django/on_delete_rules.py (zeste's repository; the book, chapter Django)";

/// What a deletion of the row pointed to does, as `#[fk(on_delete = ..)]`
/// says it: `None` for nothing (`NO ACTION`, Django's `DO_NOTHING`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// The table the key points to.
    pub target: String,
    /// The column it points to.
    pub target_column: String,
    /// `cascade`, `set_null`, `restrict`, or `None`.
    pub on_delete: Option<&'static str>,
    /// The old application's own name for it.
    pub name: String,
}

/// The rules, by (table, column).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules(pub BTreeMap<(String, String), Rule>);

/// Django's rule as zeste's, or why not. `SET_DEFAULT` and `SET(..)` have no
/// equivalent: the key is then written as the database says, with a note.
/// (The same as `zeste::schema::OnDelete::from_django`, which the
/// application's `dbcheck --rules` uses: this crate does not depend on
/// zeste-query.)
pub fn zeste_rule(name: &str) -> std::result::Result<Option<&'static str>, String> {
    match name {
        "CASCADE" => Ok(Some("cascade")),
        "SET_NULL" => Ok(Some("set_null")),
        // A row that points refuses the deletion: Django raises
        // ProtectedError or RestrictedError, zeste a 409.
        "PROTECT" | "RESTRICT" => Ok(Some("restrict")),
        "DO_NOTHING" => Ok(None),
        other => Err(format!("{other} has no equivalent in zeste")),
    }
}

impl Rules {
    /// The rules file at `path`; an error says what writes one.
    pub fn read(path: &Path) -> Result<Rules> {
        let text = std::fs::read_to_string(path).map_err(|e| {
            format!(
                "{}: {e}. The rules file is written by {SCRIPT}",
                path.display()
            )
        })?;
        Rules::parse(&text).map_err(|e| {
            format!(
                "{}: {e}. The rules file is written by {SCRIPT}",
                path.display()
            )
            .into()
        })
    }

    /// The rules of a file's text: a JSON list of `[table, column, target
    /// table, target column, rule]`. A rule zeste has no equivalent of is noted
    /// (on stderr) and taken as none: the key is written as the database says.
    pub fn parse(text: &str) -> std::result::Result<Rules, String> {
        let rows: Vec<Vec<String>> =
            serde_json::from_str(text).map_err(|e| format!("not a list of lists of text: {e}"))?;
        let mut rules = BTreeMap::new();
        let mut unknown = Vec::new();
        for row in rows {
            let [table, column, target, target_column, name] = <[String; 5]>::try_from(row)
                .map_err(|row| {
                    format!("{row:?}: expected [table, column, target, target column, rule]")
                })?;
            let on_delete = match zeste_rule(&name) {
                Ok(rule) => rule,
                Err(why) => {
                    unknown.push(format!("{table}.{column}: {why}"));
                    None
                }
            };
            rules.insert(
                (table, column),
                Rule {
                    target,
                    target_column,
                    on_delete,
                    name,
                },
            );
        }
        for note in unknown {
            eprintln!("  note: {note}; written as the database says");
        }
        Ok(Rules(rules))
    }

    /// No rules: no `--rules`, or an empty file.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The rule of the key `table.column`, if the file has one.
    pub fn get(&self, table: &str, column: &str) -> Option<&Rule> {
        self.0.get(&(table.to_owned(), column.to_owned()))
    }

    /// The rule zeste's deletion does for a key the database gives no rule
    /// (`database` is the key's `ON DELETE`, `None` for `NO ACTION`):
    /// `Some(rule)` when the file says one, to be written `in_code`.
    pub fn in_code(
        &self,
        table: &str,
        column: &str,
        database: Option<&str>,
    ) -> Option<&'static str> {
        match database {
            Some(_) => None,
            None => self.get(table, column)?.on_delete,
        }
    }
}

/// A model's source with its `#[fk(..)]` attributes given the rules: each
/// key on a field whose column has a rule in the file is written
/// `on_delete = <rule>, in_code` (or without either, for none), in place of
/// what it said. Keys `external` too: their target may be a foreign table,
/// which a cascade reaches. Answers the new source and how many keys
/// changed.
pub fn rewrite_keys(source: &str, table: &str, rules: &Rules) -> (String, usize) {
    let mut out = String::with_capacity(source.len());
    let mut changed = 0;
    let lines: Vec<&str> = source.split_inclusive('\n').collect();
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        let trimmed = line.trim_start();
        if !trimmed.starts_with("#[fk(") {
            out.push_str(line);
            at += 1;
            continue;
        }
        let (end, args) = fk_attribute(&lines, at);
        let rewritten = field_column(&lines[end + 1..])
            .and_then(|column| rules.get(table, &column))
            .and_then(|rule| with_rule(&args, rule));
        match rewritten {
            // One line: `cargo fmt`, run after, wraps it again if long.
            Some(new) => {
                let indent = &line[..line.len() - trimmed.len()];
                let newline = if lines[end].ends_with('\n') { "\n" } else { "" };
                out.push_str(&format!("{indent}{new}{newline}"));
                changed += 1;
            }
            None => lines[at..=end].iter().for_each(|l| out.push_str(l)),
        }
        at = end + 1;
    }
    (out, changed)
}

/// The `#[fk(…)]` attribute starting at line `at`: on one line or, as
/// rustfmt writes a long one, on several (`#[fk(` … `)]`). Its last line,
/// and its arguments.
fn fk_attribute(lines: &[&str], at: usize) -> (usize, Vec<String>) {
    let end = (at..lines.len())
        .find(|&n| lines[n].trim_end().ends_with(")]"))
        .unwrap_or(at);
    let text: String = lines[at..=end]
        .iter()
        .map(|l| l.trim())
        .collect::<Vec<_>>()
        .join(" ");
    let args = text
        .trim_start_matches("#[fk(")
        .trim_end_matches(")]")
        .trim()
        .trim_end_matches(',')
        .trim()
        .to_owned();
    let args = args
        .split(',')
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(str::to_owned)
        .collect();
    (end, args)
}

/// The column of the field an attribute is on: the next `pub name:` line
/// of `after` (`r#type` is `type`).
fn field_column(after: &[&str]) -> Option<String> {
    Some(
        after
            .iter()
            .map(|l| l.trim_start())
            .find(|l| !l.starts_with("#[") && !l.starts_with("///"))?
            .strip_prefix("pub ")?
            .split(':')
            .next()?
            .trim()
            .trim_start_matches("r#")
            .to_owned(),
    )
}

/// The attribute given `rule`: `on_delete = <rule>, in_code` after what the
/// key points to, before `constraint = ..` and what follows, as inspect
/// writes it (neither, for no rule). `None` when it says so already, in
/// whatever order.
fn with_rule(args: &[String], rule: &Rule) -> Option<String> {
    let had = args
        .iter()
        .find_map(|a| a.strip_prefix("on_delete = "))
        .filter(|r| *r != "no_action");
    let in_code = args.iter().any(|a| a == "in_code");
    if had == rule.on_delete && in_code == rule.on_delete.is_some() {
        return None;
    }
    let mut parts: Vec<String> = args
        .iter()
        .filter(|a| !a.starts_with("on_delete = ") && *a != "in_code")
        .cloned()
        .collect();
    let place = parts
        .iter()
        .position(|a| a.starts_with("constraint = "))
        .unwrap_or(parts.len());
    if let Some(rule) = rule.on_delete {
        parts.insert(place, "in_code".to_owned());
        parts.insert(place, format!("on_delete = {rule}"));
    }
    Some(format!("#[fk({})]", parts.join(", ")))
}

/// The models kept from an earlier apply get the rules file's rules on
/// their keys (`#[fk(.., on_delete = …, in_code)]`), as the new ones do.
pub(super) fn rules_on_kept(plan: &Plan, have: &BTreeMap<String, PathBuf>) -> Result {
    let mut changed = 0;
    for (table, path) in have {
        if !plan.tables.contains_key(table) {
            continue;
        }
        let source = std::fs::read_to_string(path)?;
        let (out, keys) = rewrite_keys(&source, table, &plan.rules);
        if keys > 0 {
            std::fs::write(path, out)?;
            println!("  {keys} keys given their rule in {}", path.display());
            changed += keys;
        }
    }
    if changed > 0 {
        println!("{changed} keys of the models kept given the rules file's rule.");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
