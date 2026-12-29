//! The lint's rules, one function each, run by [`lint`](super::lint) in
//! this order (the problems come out in it).

use super::Problem;
use crate::meta::{Declared, Table};
use crate::relation::Relation;

/// The columns of a table: a model's, or a link table's (`id` and its two
/// keys); `None` when no model has it.
fn columns_of(tables: &[Table], name: &str) -> Option<Vec<&'static str>> {
    if let Some(table) = tables.iter().find(|t| t.name == name) {
        return Some(table.columns.iter().map(|c| c.name).collect());
    }
    tables
        .iter()
        .flat_map(|t| t.links)
        .find(|l| l.name == name)
        .map(|l| vec!["id", l.from_column, l.to_column])
}

/// How a column's key is declared by the name of its table: `Some(true)`
/// when it says `external`, `None` when it is not declared so.
fn by_table(table: &Table, column: &str) -> Option<bool> {
    table.declared.iter().find_map(|d| match d {
        Declared::KeyByTable {
            column: c,
            external,
            ..
        } if *c == column => Some(*external),
        _ => None,
    })
}

/// A table's keys: each points to a table and a column that are there
/// (or says `external`), and one declared by its table is followed.
pub(super) fn keys(
    table: &Table,
    tables: &[Table],
    relations: &[Relation],
    problems: &mut Vec<Problem>,
) {
    for column in table.columns {
        let Some(reference) = column.references else {
            continue;
        };
        let named = by_table(table, column.name);
        let target = columns_of(tables, reference.table);
        match (&target, named) {
            (None, Some(true)) => continue,
            (None, _) => problems.push(Problem::UnknownTable {
                table: table.name,
                column: column.name,
                target: reference.table,
                by_table: named.is_some(),
            }),
            (Some(_), Some(true)) => problems.push(Problem::NotExternal {
                table: table.name,
                column: column.name,
                target: reference.table,
            }),
            (Some(columns), _) if !columns.contains(&reference.column) => {
                problems.push(Problem::UnknownColumn {
                    table: table.name,
                    column: column.name,
                    target: reference.table,
                    target_column: reference.column,
                });
            }
            _ => {}
        }
        followed(
            table,
            column.name,
            reference.table,
            named,
            target.is_some(),
            relations,
            problems,
        );
    }
}

/// A key by the name of its table is followed by a relation the
/// application lists: one, unless it says `unfollowed`.
fn followed(
    table: &Table,
    column: &'static str,
    target: &'static str,
    named: Option<bool>,
    found: bool,
    relations: &[Relation],
    problems: &mut Vec<Problem>,
) {
    let unfollowed = table.declared.iter().any(|d| {
        matches!(d, Declared::KeyByTable { column: c, unfollowed: true, .. }
                if *c == column)
    });
    if named == Some(false) && found {
        let followers: Vec<&Relation> = relations
            .iter()
            .filter(|r| r.table == table.name && r.column == column)
            .collect();
        match (followers.as_slice(), unfollowed) {
            ([], false) => problems.push(Problem::NoRelation {
                table: table.name,
                column,
                target,
            }),
            ([], true) | ([_], false) => {}
            ([relation, ..], true) => problems.push(Problem::FollowedUnfollowed {
                table: table.name,
                column,
                relation: relation.declared_by,
            }),
            ([first, second, ..], false) => problems.push(Problem::FollowedTwice {
                table: table.name,
                column,
                first: first.declared_by,
                second: second.declared_by,
            }),
        }
    }
}

/// A table's relations back (`reverse = …`): each is declared on a key
/// that points to the table, and is not the way back of a key by table.
pub(super) fn reverses(table: &Table, tables: &[Table], problems: &mut Vec<Problem>) {
    for declared in table.declared {
        let Declared::Reverse {
            name,
            table: other,
            column,
            ..
        } = declared
        else {
            continue;
        };
        let why = match tables.iter().find(|t| t.name == *other) {
            None => Some("no model of the application has that table"),
            Some(holder) => match holder.columns.iter().find(|c| c.name == *column) {
                None => Some("that table has no such column"),
                Some(key) => match key.references {
                    // A key by table is followed by a relation declared
                    // apart, whose `back` is the way back: one way.
                    Some(reference)
                        if reference.table == table.name
                            && holder.declared.iter().any(|d| {
                                matches!(d, Declared::KeyByTable { column: c, .. }
                                        if c == column)
                            }) =>
                    {
                        Some(
                            "that key is declared by its table: the relation back is the \
                             `back` of the relation that follows it (zeste::relations!)",
                        )
                    }
                    Some(reference) if reference.table == table.name => None,
                    Some(_) => Some("that column is a key to another table"),
                    None => Some("that column is not declared as a key (#[fk(..)])"),
                },
            },
        };
        if let Some(why) = why {
            problems.push(Problem::Reverse {
                table: table.name,
                name,
                other,
                column,
                why,
            });
        }
    }
}

/// A relation listed follows a key by table of a model listed.
pub(super) fn relations_listed(
    tables: &[Table],
    relations: &[Relation],
    problems: &mut Vec<Problem>,
) {
    for relation in relations {
        let why = match tables.iter().find(|t| t.name == relation.table) {
            None => Some(
                "no model of the application has its table: list the domain of its model \
                 (`.models(…)`)",
            ),
            Some(table) => {
                let by_table = table.declared.iter().any(|d| {
                    matches!(d, Declared::KeyByTable { column, external: false, .. }
                            if *column == relation.column)
                });
                (!by_table)
                    .then_some("its key is not declared by its table there (#[fk(table = \"…\")])")
            }
        };
        if let Some(why) = why {
            problems.push(Problem::RelationKey {
                relation: relation.declared_by,
                why,
            });
        }
    }
}

/// A key has its target's type.
pub(super) fn key_types(tables: &[Table], problems: &mut Vec<Problem>) {
    for table in tables {
        for column in table.columns {
            let Some(reference) = column.references else {
                continue;
            };
            let Some(target) = tables
                .iter()
                .find(|t| t.name == reference.table)
                .and_then(|t| t.columns.iter().find(|c| c.name == reference.column))
            else {
                continue;
            };
            if !column.sql_type.eq_ignore_ascii_case(target.sql_type) {
                problems.push(Problem::KeyType {
                    table: table.name,
                    column: column.name,
                    sql_type: column.sql_type,
                    target: reference.table,
                    target_column: target.name,
                    target_type: target.sql_type,
                });
            }
        }
    }
}

/// A typed key holds the keys of the table it points to: its own table's
/// for a model's key, a model's table for another column.
pub(super) fn key_tables(tables: &[Table], problems: &mut Vec<Problem>) {
    for table in tables {
        for column in table.columns {
            let Some(hash) = column.key_of else { continue };
            let holds = tables
                .iter()
                .find(|t| crate::table_hash(t.name) == hash)
                .map(|t| t.name);
            let target = match (column.references, column.primary_key) {
                (Some(reference), _) => Some(reference.table),
                (None, true) => Some(table.name),
                (None, false) => None,
            };
            let wrong = match target {
                Some(target) => crate::table_hash(target) != hash,
                None => holds.is_none(),
            };
            if wrong {
                problems.push(Problem::KeyTable {
                    table: table.name,
                    column: column.name,
                    holds,
                    target,
                });
            }
        }
    }
}

/// A link table belongs to one `#[m2m(..)]`.
pub(super) fn links_once(tables: &[Table], problems: &mut Vec<Problem>) {
    let links: Vec<(&'static str, &'static str)> = tables
        .iter()
        .flat_map(|t| t.links.iter().map(move |l| (l.name, t.name)))
        .collect();
    for (at, (link, owner)) in links.iter().enumerate() {
        if let Some((_, other)) = links[..at].iter().find(|(name, _)| name == link) {
            problems.push(Problem::LinkTwice {
                link,
                first: other,
                second: owner,
            });
        }
    }
}

/// A prefix is the application's: one model each.
pub(super) fn prefixes_once(tables: &[Table], problems: &mut Vec<Problem>) {
    let prefixed: Vec<(&'static str, &'static str)> = tables
        .iter()
        .filter_map(|t| t.prefix.map(|p| (p, t.name)))
        .collect();
    for (at, (prefix, table)) in prefixed.iter().enumerate() {
        if let Some((_, other)) = prefixed[..at].iter().find(|(p, _)| p == prefix) {
            problems.push(Problem::PrefixTwice {
                prefix,
                first: other,
                second: table,
            });
        }
    }
}

/// A key declared by its table says its target's prefix itself.
pub(super) fn key_prefixes(tables: &[Table], problems: &mut Vec<Problem>) {
    for table in tables {
        for declared in table.declared {
            let Declared::KeyByTable {
                column,
                table: target,
                external: false,
                ..
            } = declared
            else {
                continue;
            };
            let Some(model) = tables.iter().find(|t| t.name == *target) else {
                continue;
            };
            let prefix = crate::meta::prefix_of(table.key_prefixes, column);
            if prefix != model.prefix {
                problems.push(Problem::KeyPrefix {
                    table: table.name,
                    column,
                    target,
                    prefix,
                    target_prefix: model.prefix,
                });
            }
        }
    }
}
