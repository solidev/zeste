//! The schema of a domain as a value that can be kept: what a migration
//! leaves behind, and what the next one is compared with.
//!
//! Every constraint and index is kept with its name, whether the model
//! gave it or zeste did: a later migration that drops or renames one names
//! what the database really has.

use serde::{Deserialize, Serialize};
use zeste_query::{ColumnDef, LinkTable, OnDelete, Table};

/// A name PostgreSQL accepts: it cuts longer ones itself, silently.
pub(super) fn named(parts: &[&str], suffix: &str) -> String {
    let joined = parts.join("_");
    let keep = 63 - suffix.len() - 1;
    if joined.len() <= keep {
        return format!("{joined}_{suffix}");
    }
    let mut end = keep;
    while !joined.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}_{suffix}", &joined[..end])
}

fn with_table<'a>(table: &'a str, columns: &'a [String]) -> Vec<&'a str> {
    std::iter::once(table)
        .chain(columns.iter().map(String::as_str))
        .collect()
}

/// A foreign key: the table and column pointed to, and what deleting the
/// row pointed to does (`cascade`, `set_null`, `restrict`, or nothing).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceState {
    /// The table pointed to.
    pub table: String,
    /// The column pointed to (its key).
    pub column: String,
    /// What deleting the row pointed to does: `cascade`, `set_null`,
    /// `restrict`, or `None` (nothing: PostgreSQL's `NO ACTION`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_delete: Option<String>,
    /// The name of the constraint.
    pub name: String,
    /// The name of the index on the column.
    pub index: String,
    /// Checked when the transaction commits (`DEFERRABLE INITIALLY
    /// DEFERRED`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub deferred: bool,
    /// The column has no index for the key: `index` is not made.
    #[serde(default, skip_serializing_if = "is_false")]
    pub unindexed: bool,
}

impl ReferenceState {
    /// The same key, whatever it and its index are called.
    pub fn same_target(&self, other: &ReferenceState) -> bool {
        self.table == other.table
            && self.column == other.column
            && self.on_delete == other.on_delete
            && self.deferred == other.deferred
    }
}

/// A column as a migration records it: its type, its nullability, its
/// key, uniqueness, default and foreign key, every name kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnState {
    /// The column's name.
    pub name: String,
    /// Its type, as PostgreSQL writes it (`character varying(100)`).
    pub sql_type: String,
    /// It may be NULL.
    #[serde(default, skip_serializing_if = "is_false")]
    pub nullable: bool,
    /// It is the table's primary key.
    #[serde(default, skip_serializing_if = "is_false")]
    pub primary_key: bool,
    /// The name of the constraint that makes the column unique, when it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unique: Option<String>,
    /// Its default, as SQL (`'open'`, `now()`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// The foreign key on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub references: Option<ReferenceState>,
    /// The primary key is given by the inserts: no identity.
    #[serde(default, skip_serializing_if = "is_false")]
    pub manual_key: bool,
    /// The name of the primary key's constraint, when it is not
    /// `<table>_pkey`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_name: Option<String>,
    /// The expression of a generated column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated: Option<String>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Columns that are unique together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UniqueState {
    /// The constraint's name.
    pub name: String,
    /// The columns, in order.
    pub columns: Vec<String>,
    /// Two NULLs are the same value (`NULLS NOT DISTINCT`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub nulls_not_distinct: bool,
}

/// An index beyond those of the foreign keys: on columns, or written by
/// hand (`sql`, what follows `ON <table>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexState {
    /// The index's name.
    pub name: String,
    /// Its columns, in order; none when it is written by hand.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<String>,
    /// It is a `UNIQUE` index.
    #[serde(default, skip_serializing_if = "is_false")]
    pub unique: bool,
    /// What follows `ON <table>`, for an index written by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sql: Option<String>,
    /// The condition of a partial index on columns (`WHERE …`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
}

impl IndexState {
    /// The same index, whatever it is called.
    pub fn same_but_name(&self, other: &IndexState) -> bool {
        self.columns == other.columns
            && self.unique == other.unique
            && self.sql == other.sql
            && self.condition == other.condition
    }
}

/// A condition every row satisfies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckState {
    /// The constraint's name.
    pub name: String,
    /// The condition, as SQL.
    pub sql: String,
}

/// A table as a migration records it: its columns, then what is declared
/// on several of them (uniques, indexes, conditions).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableState {
    /// The table's name.
    pub name: String,
    /// Its columns, in order.
    pub columns: Vec<ColumnState>,
    /// Its columns unique together.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uniques: Vec<UniqueState>,
    /// Its indexes, but those of the foreign keys.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub indexes: Vec<IndexState>,
    /// Its conditions (`CHECK`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<CheckState>,
}

impl TableState {
    /// The column of that name.
    pub fn column(&self, name: &str) -> Option<&ColumnState> {
        self.columns.iter().find(|c| c.name == name)
    }
}

/// Something of the schema a table needs that is not a table: an
/// enumerated type, a text search configuration. Created before the
/// tables, by its own SQL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectState {
    /// What follows `DROP` (`TYPE`, `TEXT SEARCH CONFIGURATION`).
    pub kind: String,
    /// Its name.
    pub name: String,
    /// The statements that create it.
    pub sql: String,
}

/// The tables of a domain, in the order its models are listed, with the
/// extensions and the objects they need.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// The extensions its tables need (`postgis`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<String>,
    /// The types and configurations its tables need.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<ObjectState>,
    /// The enumerated types of its columns (`#[derive(EnumType)]`) it
    /// creates: those no domain before it uses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enums: Vec<super::EnumState>,
    /// Its tables, in order.
    pub tables: Vec<TableState>,
}

fn column(table: &str, def: &ColumnDef) -> ColumnState {
    ColumnState {
        name: def.name.to_owned(),
        sql_type: def.sql_type.to_owned(),
        nullable: def.nullable,
        primary_key: def.primary_key,
        unique: def.unique.then(|| match def.unique_name {
            Some(name) => name.to_owned(),
            None => named(&[table, def.name], "key"),
        }),
        default: def.default.map(str::to_owned),
        references: def.references.map(|r| ReferenceState {
            table: r.table.to_owned(),
            column: r.column.to_owned(),
            // A rule done in code is no rule of the key's.
            on_delete: match r.on_delete {
                _ if r.in_code => None,
                OnDelete::NoAction => None,
                OnDelete::Cascade => Some("cascade".to_owned()),
                OnDelete::SetNull => Some("set_null".to_owned()),
                OnDelete::Restrict => Some("restrict".to_owned()),
            },
            name: match r.name {
                Some(name) => name.to_owned(),
                None => named(&[table, def.name], "fkey"),
            },
            index: match r.index {
                Some(name) => name.to_owned(),
                None => named(&[table, def.name], "idx"),
            },
            deferred: r.deferred,
            unindexed: r.unindexed,
        }),
        manual_key: def.primary_key && def.manual_key,
        key_name: def.key_name.map(str::to_owned),
        generated: def.generated.map(str::to_owned),
    }
}

fn owned(columns: &[&str]) -> Vec<String> {
    columns.iter().map(|c| (*c).to_owned()).collect()
}

fn table(table: &Table) -> TableState {
    TableState {
        name: table.name.to_owned(),
        columns: table
            .columns
            .iter()
            .map(|c| column(table.name, c))
            .collect(),
        uniques: table
            .uniques
            .iter()
            .map(|unique| {
                let columns = owned(unique.columns);
                UniqueState {
                    name: match unique.name {
                        Some(name) => name.to_owned(),
                        None => named(&with_table(table.name, &columns), "key"),
                    },
                    columns,
                    nulls_not_distinct: unique.nulls_not_distinct,
                }
            })
            .collect(),
        indexes: table
            .indexes
            .iter()
            .map(|index| {
                let columns = owned(index.columns);
                // A vector index is named after its column and method.
                let named_after = match &index.vector {
                    Some(v) => vec![v.column.to_owned(), v.method.to_owned()],
                    None => columns.clone(),
                };
                IndexState {
                    name: match index.name {
                        Some(name) => name.to_owned(),
                        None => named(&with_table(table.name, &named_after), "idx"),
                    },
                    columns,
                    unique: index.unique,
                    sql: match &index.vector {
                        Some(vector) => Some(vector.sql()),
                        None => index.sql.map(str::to_owned),
                    },
                    condition: index.condition.map(str::to_owned),
                }
            })
            .collect(),
        checks: table
            .checks
            .iter()
            .map(|check| CheckState {
                name: check.name.to_owned(),
                sql: check.sql.to_owned(),
            })
            .collect(),
    }
}

/// A link table is a table like another: a key, its two foreign keys, and
/// the pair unique.
fn link(link: &LinkTable) -> TableState {
    let key = |name: &str, table: &str, column: &str, sql_type: &str| ColumnState {
        name: name.to_owned(),
        sql_type: sql_type.to_owned(),
        nullable: false,
        primary_key: false,
        unique: None,
        default: None,
        references: Some(ReferenceState {
            table: table.to_owned(),
            column: column.to_owned(),
            on_delete: Some("cascade".to_owned()),
            name: named(&[link.name, name], "fkey"),
            index: named(&[link.name, name], "idx"),
            deferred: false,
            unindexed: false,
        }),
        manual_key: false,
        key_name: None,
        generated: None,
    };
    TableState {
        name: link.name.to_owned(),
        columns: vec![
            ColumnState {
                name: "id".to_owned(),
                sql_type: "bigint".to_owned(),
                nullable: false,
                primary_key: true,
                unique: None,
                default: None,
                references: None,
                manual_key: false,
                key_name: None,
                generated: None,
            },
            key(
                link.from_column,
                link.from_table,
                link.from_key,
                link.from_type,
            ),
            key(link.to_column, link.to_table, link.to_key, link.to_type),
        ],
        uniques: vec![UniqueState {
            name: named(&[link.name, link.from_column, link.to_column], "key"),
            columns: vec![link.from_column.to_owned(), link.to_column.to_owned()],
            nulls_not_distinct: false,
        }],
        indexes: Vec::new(),
        checks: Vec::new(),
    }
}

impl State {
    /// The state the models describe: their tables, then the link tables
    /// of their many-to-many relations that are not models themselves.
    pub fn of(tables: &[Table]) -> State {
        let mut out: Vec<TableState> = tables.iter().map(table).collect();
        for table in tables {
            for l in table.links {
                if !out.iter().any(|t| t.name == l.name) {
                    out.push(link(l));
                }
            }
        }
        State {
            tables: out,
            ..State::default()
        }
    }

    /// The state of a domain: its tables, and what it declares they need,
    /// every enumerated type of its columns among it. See
    /// [`State::of_domains`] for an application's domains.
    pub fn of_domain(domain: &super::Domain) -> State {
        State {
            extensions: domain.extensions.clone(),
            objects: domain.objects.clone(),
            enums: super::enums::of_tables(&domain.tables),
            ..State::of(&domain.tables)
        }
    }

    /// The states of an application's domains, in their order: an
    /// enumerated type used by several is the first one's.
    pub fn of_domains(domains: &[super::Domain]) -> Vec<State> {
        let mut states: Vec<State> = domains.iter().map(State::of_domain).collect();
        super::enums::assign(&mut states);
        states
    }

    /// The table of that name.
    pub fn table(&self, name: &str) -> Option<&TableState> {
        self.tables.iter().find(|t| t.name == name)
    }

    /// What is wrong with the names the database would be given, which
    /// PostgreSQL does not say: a name of more than 63 bytes, which it
    /// cuts (the database's name is then not the model's); and two
    /// indexes of the same name, or two constraints of a table, which
    /// happens to names zeste writes itself when it has cut them. What
    /// `zeste check` refuses.
    pub fn name_problems(&self) -> Vec<String> {
        const LONGEST: usize = 63;
        let mut problems = Vec::new();
        let mut long = |what: &str, name: &str| {
            if name.len() > LONGEST {
                problems.push(format!(
                    "{what} `{name}` is {} bytes long: PostgreSQL cuts a name at {LONGEST}, and \
                     the database would not have the name the model says. Give it a shorter one",
                    name.len()
                ));
            }
        };
        // An index, and the index of a uniqueness: one name each in the
        // schema. A key or a check: one name each in its table.
        let mut indexes: Vec<(&str, &str)> = Vec::new();
        let mut constraints: Vec<(&str, &str)> = Vec::new();
        for table in &self.tables {
            let at = table.name.as_str();
            long("the table", at);
            for column in &table.columns {
                long("the column", &column.name);
                indexes.extend(column.unique.as_deref().map(|name| (at, name)));
                if let Some(references) = &column.references {
                    constraints.push((at, references.name.as_str()));
                    if !references.unindexed {
                        indexes.push((at, references.index.as_str()));
                    }
                }
            }
            indexes.extend(table.uniques.iter().map(|u| (at, u.name.as_str())));
            indexes.extend(table.indexes.iter().map(|i| (at, i.name.as_str())));
            constraints.extend(table.checks.iter().map(|c| (at, c.name.as_str())));
        }
        for (_, name) in indexes.iter().chain(&constraints) {
            long("the name", name);
        }
        let mut twice = |what: &str, a: (&str, &str), b: (&str, &str)| {
            problems.push(format!(
                "two {what} would be named `{}` (in `{}` and in `{}`): give one of them a \
                 name of its own (`name = \"…\"`, `index = \"…\"`, `constraint = \"…\"`)",
                a.1, a.0, b.0
            ));
        };
        for (i, a) in indexes.iter().enumerate() {
            if let Some(b) = indexes.iter().skip(i + 1).find(|b| b.1 == a.1) {
                twice("indexes", *a, *b);
            }
        }
        for (i, a) in constraints.iter().enumerate() {
            if let Some(b) = constraints.iter().skip(i + 1).find(|b| b == &a) {
                twice("constraints of a table", *a, *b);
            }
        }
        problems.sort();
        problems.dedup();
        problems
    }

    /// The names of every constraint and index, each with the table that
    /// has it: an index's name is unique in a schema, a constraint's in
    /// its table.
    pub fn names(&self) -> Vec<(&str, &str)> {
        let mut out = Vec::new();
        for table in &self.tables {
            let at = table.name.as_str();
            for column in &table.columns {
                out.extend(column.unique.as_deref().map(|name| (at, name)));
                if let Some(references) = &column.references {
                    out.push((at, references.name.as_str()));
                    out.push((at, references.index.as_str()));
                }
            }
            out.extend(table.uniques.iter().map(|u| (at, u.name.as_str())));
            out.extend(table.indexes.iter().map(|i| (at, i.name.as_str())));
            out.extend(table.checks.iter().map(|c| (at, c.name.as_str())));
        }
        out
    }
}
