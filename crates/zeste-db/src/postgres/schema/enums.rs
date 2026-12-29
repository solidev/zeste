//! The enumerated types of the models (`#[derive(EnumType)]`) against the
//! database's: each exists, with the same labels in the same order.

use zeste_query::{Table, Value};

use super::Difference;
use crate::Db;
use crate::Error;

impl Db {
    /// The enumerated types of the columns of `tables`, each compared with
    /// the database's: missing, labels on one side only, another order (a
    /// [`Difference::EnumOrder`], said and not an error).
    pub async fn check_enum_types(&self, tables: &[Table]) -> Result<Vec<Difference>, Error> {
        let mut seen: Vec<&str> = Vec::new();
        let mut differences = Vec::new();
        for column in tables.iter().flat_map(|t| t.columns.iter()) {
            let (Some(name), Some(choices)) = (column.enum_type, column.choices) else {
                continue;
            };
            if seen.contains(&name) {
                continue;
            }
            seen.push(name);
            let model: Vec<String> = choices
                .values
                .iter()
                .map(|(v, _)| (*v).to_owned())
                .collect();
            let rows: Vec<(String,)> = self
                .query_sql(
                    "SELECT e.enumlabel::text FROM pg_enum e \
                     WHERE e.enumtypid = to_regtype($1) ORDER BY e.enumsortorder",
                    &[Value::Text(name.to_owned())],
                )
                .await?;
            let database: Vec<String> = rows.into_iter().map(|r| r.0).collect();
            differences.extend(compare(name, model, database));
        }
        Ok(differences)
    }
}

/// One type's labels, the model's and the database's (none: no type).
fn compare(name: &str, model: Vec<String>, database: Vec<String>) -> Option<Difference> {
    if database.is_empty() {
        return Some(Difference::MissingType {
            name: name.to_owned(),
        });
    }
    let not_in_database: Vec<String> = model
        .iter()
        .filter(|l| !database.contains(l))
        .cloned()
        .collect();
    let not_in_model: Vec<String> = database
        .iter()
        .filter(|l| !model.contains(l))
        .cloned()
        .collect();
    if !not_in_database.is_empty() || !not_in_model.is_empty() {
        return Some(Difference::EnumLabels {
            name: name.to_owned(),
            not_in_database,
            not_in_model,
        });
    }
    (model != database).then(|| Difference::EnumOrder {
        name: name.to_owned(),
        model,
        database,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(text: &str) -> Vec<String> {
        text.split(',').map(str::to_owned).collect()
    }

    #[test]
    fn the_same_labels_in_another_order_are_said() {
        let found = compare("mood", labels("sad,ok"), labels("ok,sad"));
        assert!(matches!(found, Some(Difference::EnumOrder { .. })));
        assert_eq!(compare("mood", labels("sad,ok"), labels("sad,ok")), None);
        let missing = compare("mood", labels("sad"), Vec::new());
        assert_eq!(
            missing.unwrap().to_string(),
            "the enumerated type mood does not exist: migrate"
        );
    }
}
