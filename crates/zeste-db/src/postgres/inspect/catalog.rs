//! The catalog's queries that a table's state is read from: its tables,
//! columns, constraints and indexes, each one statement over the whole
//! schema (`pg_class`, `pg_attribute`, `pg_constraint`, `pg_index`).
//!
//! [`Db::inspect`] runs them once, then reads each table's rows from
//! their results (`table.rs`).

use std::collections::BTreeSet;

use zeste_query::Value;

use super::{Constraint, Index, Inspected, Problem, split};
use crate::Error;
use crate::postgres::Db;
use crate::postgres::row::{Row, get};

/// The tables of the schema, by name. Those zeste or an extension owns,
/// and partitions, are left out (`out.left_out`); a partitioned table is
/// kept, with its problem.
pub(super) async fn tables(
    db: &Db,
    at: &[Value],
    out: &mut Inspected,
) -> Result<BTreeSet<String>, Error> {
    let tables: Vec<(String, String, bool, bool)> = db
        .query_sql(
            "SELECT c.relname::text, c.relkind::text, \
               EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = 'pg_class'::regclass \
                 AND d.objid = c.oid AND d.deptype = 'e'), c.relispartition \
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = $1 AND c.relkind IN ('r', 'p') ORDER BY c.relname",
            at,
        )
        .await?;
    let mut names = BTreeSet::new();
    for (name, kind, extension, partition) in tables {
        if name == "zeste_migrations" {
            out.left_out
                .push((name, "zeste's record of the migrations applied".to_owned()));
            continue;
        }
        // The tables of zeste's plugins (`zeste_audit`, `zeste_mail`…):
        // the plugin models them.
        if name.starts_with("zeste_") {
            out.left_out
                .push((name, "a table of one of zeste's plugins".to_owned()));
            continue;
        }
        if extension {
            out.left_out
                .push((name, "a table of an extension".to_owned()));
            continue;
        }
        if partition {
            out.left_out
                .push((name, "a partition: its table is modelled".to_owned()));
            continue;
        }
        if kind == "p" {
            out.problems.push(Problem {
                table: name.clone(),
                what: "a partitioned table".to_owned(),
            });
        }
        names.insert(name);
    }
    Ok(names)
}

/// Every column of the schema's tables, in order: table, name, type, not
/// null, identity, generated, default, comment, and whether the default is
/// the next value of a sequence the column owns (`serial`, `bigserial`).
pub(super) async fn columns(db: &Db, at: &[Value]) -> Result<Vec<Row>, Error> {
    db.query_sql(
        "SELECT c.relname::text, a.attname::text, format_type(a.atttypid, a.atttypmod), \
               a.attnotnull, a.attidentity::text, a.attgenerated::text, \
               pg_get_expr(d.adbin, d.adrelid), col_description(a.attrelid, a.attnum), \
               EXISTS (SELECT 1 FROM pg_depend owned \
                 JOIN pg_class s ON s.oid = owned.objid AND s.relkind = 'S' \
                 JOIN pg_depend used ON used.refobjid = s.oid \
                   AND used.refclassid = 'pg_class'::regclass \
                 WHERE owned.classid = 'pg_class'::regclass AND owned.deptype = 'a' \
                   AND owned.refclassid = 'pg_class'::regclass \
                   AND owned.refobjid = a.attrelid AND owned.refobjsubid = a.attnum \
                   AND used.classid = 'pg_attrdef'::regclass AND used.objid = d.oid) \
             FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid \
             JOIN pg_namespace n ON n.oid = c.relnamespace \
             LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
             WHERE n.nspname = $1 AND c.relkind IN ('r', 'p') AND a.attnum > 0 \
               AND NOT a.attisdropped \
             ORDER BY c.relname, a.attnum",
        at,
    )
    .await
}

/// Every constraint of the schema's tables but `NOT NULL`, with its
/// columns, its target and its definition.
pub(super) async fn constraints(db: &Db, at: &[Value]) -> Result<Vec<Constraint>, Error> {
    let constraints: Vec<Row> = db
        .query_sql(
            "SELECT c.conrelid::regclass::text, c.conname::text, c.contype::text, \
               array_to_string(ARRAY(SELECT a.attname::text \
                 FROM unnest(c.conkey) WITH ORDINALITY k(n, o) \
                 JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.n \
                 ORDER BY k.o), ','), \
               COALESCE((SELECT t.relname::text FROM pg_class t \
                 WHERE t.oid = c.confrelid AND t.relnamespace = c.connamespace), \
                 c.confrelid::regclass::text, ''), \
               array_to_string(ARRAY(SELECT a.attname::text \
                 FROM unnest(c.confkey) WITH ORDINALITY k(n, o) \
                 JOIN pg_attribute a ON a.attrelid = c.confrelid AND a.attnum = k.n \
                 ORDER BY k.o), ','), \
               c.confdeltype::text, c.confupdtype::text, c.condeferrable, c.condeferred, \
               pg_get_constraintdef(c.oid), \
               (SELECT r.relname::text FROM pg_class r WHERE r.oid = c.conrelid) \
             FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace \
             WHERE n.nspname = $1 AND c.conrelid <> 0 AND c.contype <> 'n' \
             ORDER BY 1, c.conname",
            at,
        )
        .await?;
    constraints
        .iter()
        .map(|row| {
            Ok(Constraint {
                table: get(row, 11)?,
                name: get(row, 1)?,
                kind: get(row, 2)?,
                columns: split(&get::<String>(row, 3)?),
                target: get(row, 4)?,
                target_columns: split(&get::<String>(row, 5)?),
                on_delete: get(row, 6)?,
                on_update: get(row, 7)?,
                deferrable: get(row, 8)?,
                deferred: get(row, 9)?,
                definition: get(row, 10)?,
            })
        })
        .collect()
}

/// Every index of the schema's tables; `plain` when it is one the derive
/// writes from columns alone (btree, no expression, default operators and
/// collation), but for its `condition`; `owned` when a constraint made it.
pub(super) async fn indexes(db: &Db, at: &[Value]) -> Result<Vec<Index>, Error> {
    let indexes: Vec<Row> = db
        .query_sql(
            "SELECT t.relname::text, i.relname::text, x.indisunique, x.indisprimary, \
               array_to_string(ARRAY(SELECT a.attname::text \
                 FROM unnest(x.indkey::int2[]) WITH ORDINALITY k(n, o) \
                 JOIN pg_attribute a ON a.attrelid = x.indrelid AND a.attnum = k.n \
                 ORDER BY k.o), ','), \
               x.indexprs IS NULL AND m.amname = 'btree' \
                 AND x.indnkeyatts = x.indnatts \
                 AND NOT EXISTS (SELECT 1 FROM unnest(x.indoption::int2[]) o WHERE o <> 0) \
                 AND NOT EXISTS (SELECT 1 FROM unnest(x.indclass::oid[]) oc \
                   JOIN pg_opclass o ON o.oid = oc WHERE NOT o.opcdefault) \
                 AND NOT EXISTS (SELECT 1 FROM unnest(x.indcollation::oid[]) co \
                   WHERE co <> 0 AND co <> 100), \
               EXISTS (SELECT 1 FROM pg_constraint c WHERE c.conindid = x.indexrelid \
                 AND c.conrelid = x.indrelid AND c.contype IN ('p', 'u', 'x')), \
               pg_get_indexdef(x.indexrelid), pg_get_expr(x.indpred, x.indrelid) \
             FROM pg_index x JOIN pg_class i ON i.oid = x.indexrelid \
             JOIN pg_class t ON t.oid = x.indrelid \
             JOIN pg_namespace n ON n.oid = t.relnamespace \
             JOIN pg_am m ON m.oid = i.relam \
             WHERE n.nspname = $1 ORDER BY t.relname, i.relname",
            at,
        )
        .await?;
    indexes
        .iter()
        .map(|row| {
            Ok(Index {
                table: get(row, 0)?,
                name: get(row, 1)?,
                unique: get(row, 2)?,
                primary: get(row, 3)?,
                columns: split(&get::<String>(row, 4)?),
                plain: get(row, 5)?,
                owned: get(row, 6)?,
                definition: get(row, 7)?,
                condition: get(row, 8)?,
            })
        })
        .collect()
}
