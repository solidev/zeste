//! What a schema has besides its tables: the extensions installed, its
//! enumerated types, text search configurations and functions (created by
//! a migration before the tables), and what is said but not modelled
//! (views, routines, triggers, sequences, other types).

use std::collections::BTreeMap;

use zeste_query::Value;

use super::quote;
use crate::Error;
use crate::postgres::Db;
use crate::postgres::migrations::{EnumState, ObjectState, State};

/// The extensions of the database, `plpgsql` left out.
pub(super) async fn extensions(db: &Db) -> Result<Vec<String>, Error> {
    let extensions: Vec<(String,)> = db
        .query_sql(
            "SELECT extname::text FROM pg_extension WHERE extname <> 'plpgsql' \
             ORDER BY extname",
            &[],
        )
        .await?;
    Ok(extensions.into_iter().map(|(name,)| name).collect())
}

/// The enumerated types of the schema, each with its labels in order (as
/// `#[derive(EnumType)]` declares them, so that their migrations change
/// them with `ALTER TYPE`).
pub(super) async fn enums(db: &Db, at: &[Value], state: &mut State) -> Result<(), Error> {
    let enums: Vec<(String, Vec<String>)> = db
        .query_sql(
            "SELECT t.typname::text, array_agg(e.enumlabel::text ORDER BY e.enumsortorder) \
             FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace \
             JOIN pg_enum e ON e.enumtypid = t.oid \
             WHERE n.nspname = $1 \
               AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = t.oid \
                 AND d.deptype = 'e') \
             GROUP BY t.typname ORDER BY t.typname",
            at,
        )
        .await?;
    state.enums.extend(
        enums
            .into_iter()
            .map(|(name, labels)| EnumState { name, labels }),
    );
    Ok(())
}

/// The text search configurations of the schema, each created with its
/// parser and its mappings.
pub(super) async fn configurations(db: &Db, at: &[Value], state: &mut State) -> Result<(), Error> {
    let configurations: Vec<(String, String)> = db
        .query_sql(
            "SELECT c.cfgname::text, quote_ident(pn.nspname) || '.' || quote_ident(p.prsname) \
             FROM pg_ts_config c JOIN pg_namespace n ON n.oid = c.cfgnamespace \
             JOIN pg_ts_parser p ON p.oid = c.cfgparser \
             JOIN pg_namespace pn ON pn.oid = p.prsnamespace \
             WHERE n.nspname = $1 \
               AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = c.oid \
                 AND d.deptype = 'e') \
             ORDER BY c.cfgname",
            at,
        )
        .await?;
    for (name, parser) in configurations {
        let mappings: Vec<(String, String)> = db
            .query_sql(
                "SELECT t.alias::text, string_agg(m.mapdict::regdictionary::text, ', ' \
                   ORDER BY m.mapseqno) \
                 FROM pg_ts_config c \
                 JOIN pg_namespace n ON n.oid = c.cfgnamespace \
                 JOIN pg_ts_config_map m ON m.mapcfg = c.oid \
                 JOIN ts_token_type(c.cfgparser) t ON t.tokid = m.maptokentype \
                 WHERE n.nspname = $1 AND c.cfgname = $2 \
                 GROUP BY t.alias ORDER BY t.alias",
                &[at[0].clone(), Value::Text(name.clone())],
            )
            .await?;
        // The tokens that have the same dictionaries, together.
        let mut by_dictionaries: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (token, dictionaries) in mappings {
            by_dictionaries.entry(dictionaries).or_default().push(token);
        }
        let mut sql = format!(
            "CREATE TEXT SEARCH CONFIGURATION {} (PARSER = {parser});",
            quote(&name)
        );
        for (dictionaries, tokens) in by_dictionaries {
            sql.push_str(&format!(
                "\nALTER TEXT SEARCH CONFIGURATION {} ADD MAPPING FOR {} WITH {dictionaries};",
                quote(&name),
                tokens.join(", ")
            ));
        }
        state.objects.push(ObjectState {
            kind: "TEXT SEARCH CONFIGURATION".to_owned(),
            name,
            sql,
        });
    }
    Ok(())
}

/// The functions of the schema: an index or a default may use them.
pub(super) async fn functions(
    db: &Db,
    schema: &str,
    at: &[Value],
    state: &mut State,
) -> Result<(), Error> {
    let functions: Vec<(String, String)> = db
        .query_sql(
            "SELECT p.proname::text || '(' || pg_get_function_identity_arguments(p.oid) || ')', \
               pg_get_functiondef(p.oid) \
             FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
             WHERE n.nspname = $1 AND p.prokind = 'f' \
               AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = p.oid \
                 AND d.deptype = 'e') \
             ORDER BY 1",
            at,
        )
        .await?;
    for (name, definition) in functions {
        // Unqualified, so that it is created in the schema migrated.
        let sql = definition
            .replacen(&format!("FUNCTION {}.", quote(schema)), "FUNCTION ", 1)
            .replacen(&format!("FUNCTION {schema}."), "FUNCTION ", 1);
        state.objects.push(ObjectState {
            kind: "FUNCTION".to_owned(),
            name,
            sql: format!("{};", sql.trim_end()),
        });
    }
    Ok(())
}

/// What else the schema has, as notes: said, not modelled.
pub(super) async fn others(db: &Db, at: &[Value]) -> Result<Vec<String>, Error> {
    let others: Vec<(String, String)> = db
        .query_sql(
            "SELECT 'view', c.relname::text FROM pg_class c \
               JOIN pg_namespace n ON n.oid = c.relnamespace \
               WHERE n.nspname = $1 AND c.relkind IN ('v', 'm') \
               AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = c.oid \
                 AND d.deptype = 'e') \
             UNION ALL SELECT 'routine', p.proname::text FROM pg_proc p \
               JOIN pg_namespace n ON n.oid = p.pronamespace \
               WHERE n.nspname = $1 AND p.prokind <> 'f' \
               AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = p.oid \
                 AND d.deptype = 'e') \
             UNION ALL SELECT 'trigger', t.tgname::text || ' on ' || c.relname::text \
               FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid \
               JOIN pg_namespace n ON n.oid = c.relnamespace \
               WHERE n.nspname = $1 AND NOT t.tgisinternal \
             UNION ALL SELECT 'sequence', c.relname::text FROM pg_class c \
               JOIN pg_namespace n ON n.oid = c.relnamespace \
               WHERE n.nspname = $1 AND c.relkind = 'S' \
               AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = c.oid \
                 AND d.deptype IN ('a', 'i', 'e')) \
             UNION ALL SELECT 'type', t.typname::text FROM pg_type t \
               JOIN pg_namespace n ON n.oid = t.typnamespace \
               WHERE n.nspname = $1 AND t.typtype IN ('d', 'c', 'r') \
               AND (t.typtype <> 'c' OR EXISTS (SELECT 1 FROM pg_class c \
                 WHERE c.oid = t.typrelid AND c.relkind = 'c')) \
               AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = t.oid \
                 AND d.deptype = 'e') \
             ORDER BY 1, 2",
            at,
        )
        .await?;
    Ok(others
        .into_iter()
        .map(|(kind, name)| format!("{kind} {name}: not modelled"))
        .collect())
}
