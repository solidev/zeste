//! [`Db::check_constraints`]: the unique, check and exclusion constraints
//! and the indexes the models declare, compared with the database's.
//!
//! For each table, the database's constraints and indexes are read
//! (`constraints_of`, `indexes_of`); each one the models declare is then
//! looked for, by its name, then by what it is, and taken from the lists
//! (`Comparing`): what is left is unknown to the models.

use zeste_query::{Table, Value};

use super::{Difference, quote};
use crate::Db;
use crate::Error;
use crate::postgres::migrations::TableState;

/// A constraint of the database: name, kind (`f`, `u`, `c`), columns,
/// definition.
type Constraint = (String, String, String, String);

/// An index of the database: name, unique, columns, plain (its columns
/// alone say it), owned by a constraint, definition.
type Index = (String, bool, String, bool, bool, String);

impl Db {
    /// Compares the constraints and the indexes the models declare with
    /// those of the tables: foreign keys, uniqueness, conditions, indexes.
    /// Each is looked for by its name, then by what it is: the same thing
    /// under another name is a difference of names, which matters the day
    /// a migration drops or renames it.
    ///
    /// Not compared: what a foreign key does on delete, the text of a
    /// condition or of an index written by hand (found by name only), and
    /// primary keys.
    pub async fn check_constraints(&self, tables: &[Table]) -> Result<Vec<Difference>, Error> {
        use crate::postgres::migrations::State;
        let mut differences = Vec::new();
        for table in &State::of(tables).tables {
            let at = Value::Text(quote(&table.name));
            let constraints = constraints_of(self, &at).await?;
            let mut indexes = indexes_of(self, &at).await?;
            if constraints.is_empty()
                && indexes.is_empty()
                && self.columns_of(&table.name).await?.is_empty()
            {
                // No table: `check_schema` says so.
                continue;
            }
            // Every index the table has on these columns, a constraint's
            // included: an index asked for on them is not missing.
            let covered: Vec<String> = indexes
                .iter()
                .filter(|index| index.3)
                .map(|index| index.2.clone())
                .collect();
            indexes.retain(|index| !index.4);
            let mut comparing = Comparing {
                table: &table.name,
                constraints,
                indexes,
                covered,
                differences: &mut differences,
            };
            comparing.constraints(table);
            comparing.indexes(table);
            comparing.unknown();
        }
        Ok(differences)
    }
}

/// The keys, uniques and conditions of a table (`to_regclass($1)`).
async fn constraints_of(db: &Db, at: &Value) -> Result<Vec<Constraint>, Error> {
    db.query_sql(
        "SELECT c.conname::text, c.contype::text, array_to_string(ARRAY(\
               SELECT a.attname::text FROM unnest(c.conkey) WITH ORDINALITY k(n, o) \
               JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.n \
               ORDER BY k.o), ','), pg_get_constraintdef(c.oid) \
             FROM pg_constraint c \
             WHERE c.conrelid = to_regclass($1) AND c.contype IN ('f', 'u', 'c') \
             ORDER BY c.conname",
        std::slice::from_ref(at),
    )
    .await
}

/// The indexes of a table, its primary key's left out.
async fn indexes_of(db: &Db, at: &Value) -> Result<Vec<Index>, Error> {
    db.query_sql(
        "SELECT i.relname::text, x.indisunique, array_to_string(ARRAY(\
               SELECT a.attname::text \
               FROM unnest(x.indkey::int2[]) WITH ORDINALITY k(n, o) \
               JOIN pg_attribute a ON a.attrelid = x.indrelid AND a.attnum = k.n \
               ORDER BY k.o), ','), \
               x.indexprs IS NULL AND x.indpred IS NULL AND m.amname = 'btree' \
                 AND NOT EXISTS (SELECT 1 FROM unnest(x.indclass::oid[]) oc \
                   JOIN pg_opclass o ON o.oid = oc WHERE NOT o.opcdefault), \
               EXISTS (SELECT 1 FROM pg_constraint c WHERE c.conindid = x.indexrelid \
                 AND c.conrelid = x.indrelid), \
               pg_get_indexdef(x.indexrelid) \
             FROM pg_index x JOIN pg_class i ON i.oid = x.indexrelid \
             JOIN pg_am m ON m.oid = i.relam \
             WHERE x.indrelid = to_regclass($1) AND NOT x.indisprimary \
             ORDER BY i.relname",
        std::slice::from_ref(at),
    )
    .await
}

/// One table compared: the database's constraints and indexes not yet
/// matched with one the models declare.
struct Comparing<'a> {
    table: &'a str,
    constraints: Vec<Constraint>,
    indexes: Vec<Index>,
    /// The columns of every plain index, a constraint's included.
    covered: Vec<String>,
    differences: &'a mut Vec<Difference>,
}

fn listed(columns: &[String]) -> String {
    format!("({})", columns.join(", "))
}

impl Comparing<'_> {
    /// The columns' uniques and keys, the uniques together, the
    /// conditions.
    fn constraints(&mut self, table: &TableState) {
        for column in &table.columns {
            let one = std::slice::from_ref(&column.name);
            if let Some(name) = &column.unique {
                self.constraint("u", one, name, format!("unique {}", listed(one)));
            }
            if let Some(references) = &column.references {
                let what = format!("the key on {}", listed(one));
                self.constraint("f", one, &references.name, what);
            }
        }
        for unique in &table.uniques {
            let what = format!("unique {}", listed(&unique.columns));
            self.constraint("u", &unique.columns, &unique.name, what);
        }
        for check in &table.checks {
            self.constraint("c", &[], &check.name, "the condition".to_owned());
        }
    }

    /// One constraint the models declare, found by its name, or by its
    /// kind and columns (a condition only by its name).
    fn constraint(&mut self, kind: &str, columns: &[String], name: &str, what: String) {
        let columns = columns.join(",");
        let found = self
            .constraints
            .iter()
            .position(|c| c.0 == name)
            .or_else(|| {
                self.constraints
                    .iter()
                    .position(|c| kind != "c" && c.1 == kind && c.2 == columns)
            });
        match found.map(|at| self.constraints.remove(at)) {
            Some(there) if there.0 == name => {}
            Some(there) => self.differences.push(Difference::Name {
                table: self.table.to_owned(),
                what,
                model: name.to_owned(),
                database: there.0,
                index: false,
            }),
            None => self.differences.push(Difference::MissingConstraint {
                table: self.table.to_owned(),
                what,
                name: name.to_owned(),
            }),
        }
    }

    /// The keys' indexes (unless a key is declared unindexed), then the
    /// indexes declared.
    fn indexes(&mut self, table: &TableState) {
        for column in &table.columns {
            if let Some(references) = &column.references
                && !references.unindexed
            {
                self.index(
                    std::slice::from_ref(&column.name),
                    false,
                    true,
                    &references.index,
                );
            }
        }
        for declared in &table.indexes {
            // A partial index is found by its name, as one written by hand.
            let plain = declared.sql.is_none() && declared.condition.is_none();
            self.index(&declared.columns, declared.unique, plain, &declared.name);
        }
    }

    /// One index the models declare, found by its name, or (a plain one)
    /// by its columns; a plain index the database covers otherwise is not
    /// missing.
    fn index(&mut self, columns: &[String], unique: bool, plain: bool, name: &str) {
        let joined = columns.join(",");
        let found = self.indexes.iter().position(|i| i.0 == name).or_else(|| {
            self.indexes
                .iter()
                .position(|i| plain && i.3 && i.1 == unique && i.2 == joined)
        });
        let what = match plain {
            true => format!("the index on {}", listed(columns)),
            false => "the index".to_owned(),
        };
        match found.map(|at| self.indexes.remove(at)) {
            Some(there) if there.0 == name => {}
            Some(there) => self.differences.push(Difference::Name {
                table: self.table.to_owned(),
                what,
                model: name.to_owned(),
                database: there.0,
                index: true,
            }),
            None if plain && !unique && self.covered.contains(&joined) => {}
            None => self.differences.push(Difference::MissingConstraint {
                table: self.table.to_owned(),
                what,
                name: name.to_owned(),
            }),
        }
    }

    /// What is left: the database's own, unknown to the models.
    fn unknown(self) {
        let unknown = self
            .constraints
            .into_iter()
            .map(|c| (c.0, c.3))
            .chain(self.indexes.into_iter().map(|i| (i.0, i.5)));
        for (name, definition) in unknown {
            self.differences.push(Difference::UnknownConstraint {
                table: self.table.to_owned(),
                name,
                definition,
            });
        }
    }
}
