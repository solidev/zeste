//! `dbcheck --rules FILE`: each key's `on_delete` compared with the rules
//! file a Django application's `on_delete_rules.py` writes, what the
//! database itself cannot say.

use zeste_api::Application;
use zeste_api::serde_json;

use super::Result;

/// `dbcheck --rules FILE`: the keys whose rule is not the file's, printed;
/// an error when there is one.
pub(super) fn rules_said(app: &Application, path: &str) -> Result {
    let disagree = rules_check(&app.tables(), path)?;
    for line in &disagree {
        println!("{line}");
    }
    if !disagree.is_empty() {
        return Err(format!("{} keys whose rule is not the rules file's", disagree.len()).into());
    }
    println!("Every key has the rules file's rule.");
    Ok(())
}

/// The keys of `tables` (the models' and the foreign ones) whose
/// `on_delete` is not the one of the rules file at `path` (zeste's
/// `tools/django/on_delete_rules.py` writes it from a Django application):
/// what the database cannot say, checked against the old application.
/// A key the file does not have is not compared, nor a key to a table
/// the application does not know (`external`): no deletion of zeste's
/// reaches it.
pub(super) fn rules_check(tables: &[zeste_query::Table], path: &str) -> Result<Vec<String>> {
    use zeste_query::OnDelete;
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let rows: Vec<Vec<String>> =
        serde_json::from_str(&text).map_err(|e| format!("{path}: not a rules file: {e}"))?;
    let mut disagree = Vec::new();
    for table in tables {
        for column in table.columns {
            let Some(reference) = column.references else {
                continue;
            };
            if !tables.iter().any(|t| t.name == reference.table) {
                continue;
            }
            let Some(row) = rows
                .iter()
                .find(|row| row.len() == 5 && row[0] == table.name && row[1] == column.name)
            else {
                continue;
            };
            let Some(expected) = OnDelete::from_django(&row[4]) else {
                disagree.push(format!(
                    "{}.{}: {} has no equivalent in zeste",
                    table.name, column.name, row[4]
                ));
                continue;
            };
            if reference.on_delete != expected {
                disagree.push(format!(
                    "{}.{}: on_delete = {} in the models, {} in the rules ({})",
                    table.name,
                    column.name,
                    reference.on_delete.word(),
                    expected.word(),
                    row[4]
                ));
            }
        }
    }
    Ok(disagree)
}
