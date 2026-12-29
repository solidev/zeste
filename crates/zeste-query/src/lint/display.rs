//! What a [`Problem`] says: one sentence, what is wrong and how to fix
//! it, as `zeste check` and the lint's test print it.

use std::fmt;

use super::Problem;

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::KeyTable {
                table,
                column,
                holds,
                target,
            } => key_table(f, table, column, *holds, *target),
            Problem::KeyType {
                table,
                column,
                sql_type,
                target,
                target_column,
                target_type,
            } => key_type(
                f,
                table,
                column,
                sql_type,
                target,
                target_column,
                target_type,
            ),
            Problem::PrefixTwice {
                prefix,
                first,
                second,
            } => prefix_twice(f, prefix, first, second),
            Problem::KeyPrefix {
                table,
                column,
                target,
                prefix,
                target_prefix,
            } => key_prefix(f, table, column, target, *prefix, *target_prefix),
            Problem::LinkTwice {
                link,
                first,
                second,
            } => link_twice(f, link, first, second),
            Problem::UnknownTable {
                table,
                column,
                target,
                by_table,
            } => unknown_table(f, table, column, target, *by_table),
            Problem::UnknownColumn {
                table,
                column,
                target,
                target_column,
            } => unknown_column(f, table, column, target, target_column),
            Problem::NoRelation {
                table,
                column,
                target,
            } => no_relation(f, table, column, target),
            Problem::FollowedTwice {
                table,
                column,
                first,
                second,
            } => followed_twice(f, table, column, first, second),
            Problem::FollowedUnfollowed {
                table,
                column,
                relation,
            } => followed_unfollowed(f, table, column, relation),
            Problem::RelationKey { relation, why } => {
                write!(f, "the relation `{relation}` is listed, and {why}")
            }
            Problem::NotExternal {
                table,
                column,
                target,
            } => not_external(f, table, column, target),
            Problem::Reverse {
                table,
                name,
                other,
                column,
                why,
            } => reverse(f, table, name, other, column, why),
        }
    }
}

/// A typed key that holds another table's keys than the one it points to.
fn key_table(
    f: &mut fmt::Formatter<'_>,
    table: &str,
    column: &str,
    holds: Option<&str>,
    target: Option<&str>,
) -> fmt::Result {
    let holds = match holds {
        Some(holds) => format!("the keys of {holds}"),
        None => "the keys of a table no model has (a misspelt name?)".to_owned(),
    };
    match target {
        Some(target) => write!(
            f,
            "{table}.{column} points to {target} but its type holds {holds}: \
             name {target}'s key (`zeste::table_key!(\"{target}\")` or its model's \
             alias)"
        ),
        None => write!(f, "{table}.{column}'s type holds {holds}"),
    }
}

/// A key by table that does not say its target's prefix.
fn key_prefix(
    f: &mut fmt::Formatter<'_>,
    table: &str,
    column: &str,
    target: &str,
    prefix: Option<&str>,
    target_prefix: Option<&str>,
) -> fmt::Result {
    match target_prefix {
        Some(wanted) => write!(
            f,
            "{table}.{column} points to `{target}`, whose keys are sent as `{wanted}_…`: \
         say it, #[fk(table = \"{target}\", prefix = \"{wanted}\")]"
        ),
        None => write!(
            f,
            "{table}.{column} says its keys are sent as `{}_…`, and `{target}` has no \
         prefix: remove `prefix = …`, or give the model of `{target}` one",
            prefix.unwrap_or_default()
        ),
    }
}

/// A key to a table no model has.
fn unknown_table(
    f: &mut fmt::Formatter<'_>,
    table: &str,
    column: &str,
    target: &str,
    by_table: bool,
) -> fmt::Result {
    write!(
        f,
        "{table}.{column} points to `{target}`, which no model of the application \
         has: "
    )?;
    match by_table {
        true => write!(
            f,
            "check the name in #[fk(table = \"{target}\")], or say that the table \
             has no model with #[fk(table = \"{target}\", external)]"
        ),
        false => write!(f, "its model is missing from the application's schema"),
    }
}

/// A key by table no relation follows.
fn no_relation(f: &mut fmt::Formatter<'_>, table: &str, column: &str, target: &str) -> fmt::Result {
    write!(
        f,
        "{table}.{column} points to `{target}` by its name, and no relation follows it: \
     declare it where both models are seen (`zeste::relations! {{ <model of {table}>.\
     {column} -> <model of {target}> as …, back …; }}`), and list it in `app()`, \
     `.relations(…)`; or say that no relation follows it, #[fk(table = \"{target}\", \
     unfollowed)]"
    )
}

fn key_type(
    f: &mut fmt::Formatter<'_>,
    table: &str,
    column: &str,
    sql_type: &str,
    target: &str,
    target_column: &str,
    target_type: &str,
) -> fmt::Result {
    write!(
        f,
        "{table}.{column} is `{sql_type}`, and the key it points to, \
         {target}.{target_column}, is `{target_type}`: give the field the same type \
         (`#[column(max_length = …)]` for a text, the same integer type, or \
         `#[column(sql = \"…\")]`)"
    )
}

fn prefix_twice(
    f: &mut fmt::Formatter<'_>,
    prefix: &str,
    first: &str,
    second: &str,
) -> fmt::Result {
    write!(
        f,
        "`{first}` and `{second}` both have the prefix `{prefix}`: a client could not \
         tell their keys apart; give each model its own"
    )
}

fn link_twice(f: &mut fmt::Formatter<'_>, link: &str, first: &str, second: &str) -> fmt::Result {
    write!(
        f,
        "the link table `{link}` is declared by `{first}` and by `{second}`: declare it \
         on one side, and give the other its relation with `reverse = …` there"
    )
}

fn unknown_column(
    f: &mut fmt::Formatter<'_>,
    table: &str,
    column: &str,
    target: &str,
    target_column: &str,
) -> fmt::Result {
    write!(
        f,
        "{table}.{column} points to {target}.{target_column}, and `{target}` has no \
         such column"
    )
}

fn followed_twice(
    f: &mut fmt::Formatter<'_>,
    table: &str,
    column: &str,
    first: &str,
    second: &str,
) -> fmt::Result {
    write!(
        f,
        "{table}.{column} is followed by two relations, `{first}` and `{second}`: \
         declare one"
    )
}

fn followed_unfollowed(
    f: &mut fmt::Formatter<'_>,
    table: &str,
    column: &str,
    relation: &str,
) -> fmt::Result {
    write!(
        f,
        "{table}.{column} says `unfollowed`, and the relation `{relation}` follows it: \
         remove `unfollowed`"
    )
}

fn not_external(
    f: &mut fmt::Formatter<'_>,
    table: &str,
    column: &str,
    target: &str,
) -> fmt::Result {
    write!(
        f,
        "{table}.{column} is declared `external`, but `{target}` has a model in the \
         application: remove `external`, and declare the relation on that model"
    )
}

fn reverse(
    f: &mut fmt::Formatter<'_>,
    table: &str,
    name: &str,
    other: &str,
    column: &str,
    why: &str,
) -> fmt::Result {
    write!(
        f,
        "the relation `{name}` of `{table}` is declared on {other}.{column}: {why}"
    )
}
