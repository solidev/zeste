//! Applying migrations: [`migrate`], [`migrate_only`] and [`status`].
//!
//! The migrations of every domain are put in one order ([`ordered`]) that
//! respects what each depends on; each is applied in a transaction that
//! records it in `zeste_migrations`, with a fingerprint of its SQL, under an
//! advisory lock so that two processes never apply the same one.

use std::collections::{BTreeMap, BTreeSet};

use zeste_query::Value;

use super::diff::TO_COMPLETE;
use super::{Domain, Key, Migration, failed, migrations_of};
use crate::Db;
use crate::Error;

/// Every migration of every domain, in an order that can be applied: each
/// after the one before it in its domain and after what it depends on.
pub fn ordered(domains: &[Domain]) -> Result<Vec<Migration>, Error> {
    let mut todo = Vec::new();
    for domain in domains {
        let mut previous: Option<Key> = None;
        for mut migration in migrations_of(domain)? {
            // Its own domain's history, said like any other dependency.
            migration.depends.extend(previous.clone());
            previous = Some((migration.domain.clone(), migration.name.clone()));
            todo.push(migration);
        }
    }
    let known: BTreeSet<Key> = todo
        .iter()
        .map(|m| (m.domain.clone(), m.name.clone()))
        .collect();
    for migration in &todo {
        if let Some((domain, name)) = migration.depends.iter().find(|key| !known.contains(key)) {
            return Err(failed(format!(
                "{} {} depends on {domain} {name}, which does not exist",
                migration.domain, migration.name
            )));
        }
    }
    let mut placed: BTreeSet<Key> = BTreeSet::new();
    let mut out = Vec::new();
    while !todo.is_empty() {
        let Some(at) = todo
            .iter()
            .position(|m| m.depends.iter().all(|key| placed.contains(key)))
        else {
            let stuck: Vec<String> = todo
                .iter()
                .map(|m| format!("{} {}", m.domain, m.name))
                .collect();
            return Err(failed(format!(
                "these migrations depend on each other in a circle: {}",
                stuck.join(", ")
            )));
        };
        let migration = todo.remove(at);
        placed.insert((migration.domain.clone(), migration.name.clone()));
        out.push(migration);
    }
    Ok(out)
}

/// A short fingerprint of a migration's text, to notice that an applied
/// one was edited afterwards.
fn fingerprint(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Where a migration stands on a database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// The migration's domain.
    pub domain: String,
    /// The migration's name (`0003_family_color`).
    pub name: String,
    /// The database has it.
    pub applied: bool,
    /// Applied, and its file is no longer what was applied.
    pub changed: bool,
}

const TABLE: &str = "CREATE TABLE IF NOT EXISTS zeste_migrations (\
    domain text NOT NULL, name text NOT NULL, \
    applied_at timestamptz NOT NULL DEFAULT now(), fingerprint text NOT NULL, \
    PRIMARY KEY (domain, name))";

/// One process migrates a database at a time: the others wait here, in
/// their transaction, until the one that holds the lock ends its own.
const LOCK: &str = "SELECT pg_advisory_xact_lock(7226392130127071)";

/// What the database has. Its record is a table, `zeste_migrations`, which
/// is only created to write in it: looking at a database changes nothing.
async fn applied(db: &Db, create: bool) -> Result<BTreeMap<Key, String>, Error> {
    if create {
        // Two processes creating it at once would fail one of them.
        let tx = db.begin().await?;
        tx.db().execute_sql(LOCK, &[]).await?;
        // Without PostgreSQL's NOTICE "relation … already exists, skipping"
        // at every run.
        tx.db()
            .batch_execute("SET LOCAL client_min_messages = warning")
            .await?;
        tx.db().batch_execute(TABLE).await?;
        tx.commit().await?;
    } else {
        let there: Vec<(bool,)> = db
            .query_sql("SELECT to_regclass('zeste_migrations') IS NOT NULL", &[])
            .await?;
        if there != [(true,)] {
            return Ok(BTreeMap::new());
        }
    }
    let rows: Vec<(String, String, String)> = db
        .query_sql(
            "SELECT domain, name, fingerprint FROM zeste_migrations",
            &[],
        )
        .await?;
    Ok(rows
        .into_iter()
        .map(|(domain, name, fingerprint)| ((domain, name), fingerprint))
        .collect())
}

/// Every migration, in order, with whether the database has it.
pub async fn status(db: &Db, domains: &[Domain]) -> Result<Vec<Status>, Error> {
    let done = applied(db, false).await?;
    Ok(ordered(domains)?
        .into_iter()
        .map(|m| {
            let was = done.get(&(m.domain.clone(), m.name.clone()));
            Status {
                applied: was.is_some(),
                changed: was.is_some_and(|f| *f != fingerprint(&m.sql)),
                domain: m.domain,
                name: m.name,
            }
        })
        .collect())
}

/// Applies the migrations the database has not, in order, each in its own
/// transaction: one that fails leaves nothing of itself, and stops there.
/// Returns those applied.
///
/// Several processes can call it at once (the instances of a deployment
/// starting together): each migration is applied by one of them, the
/// others wait and find it done.
///
/// With `fake`, they are recorded as applied without being run: for a
/// database that already has the tables, the day zeste takes over from what
/// created them.
pub async fn migrate(db: &Db, domains: &[Domain], fake: bool) -> Result<Vec<Key>, Error> {
    migrate_only(db, domains, None, fake).await
}

/// [`migrate`] for some domains only (`migrate --only a,b`): every
/// domain's migrations are ordered, so that a dependency on another
/// domain is known (`documents` on `users`), and only those of `only` are
/// applied. One whose dependency outside them is not applied yet is
/// refused: apply (or record) that domain first.
pub async fn migrate_only(
    db: &Db,
    domains: &[Domain],
    only: Option<&[&str]>,
    fake: bool,
) -> Result<Vec<Key>, Error> {
    let how = if fake { How::Fake } else { How::Run };
    migrate_how(db, domains, only, how).await
}

/// [`migrate_only`] with `--fake-initial` (Django's): a domain's first
/// migration is recorded without being run when every table it creates is
/// already there (a database another program made, which zeste now
/// migrates), run when none is; the others are run. One whose tables are
/// there in part is refused: the database is neither.
pub async fn migrate_fake_initial(
    db: &Db,
    domains: &[Domain],
    only: Option<&[&str]>,
) -> Result<Vec<Key>, Error> {
    migrate_how(db, domains, only, How::FakeInitial).await
}

/// How the migrations not applied are: run, recorded, or the first of
/// each domain recorded when its tables are there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum How {
    Run,
    Fake,
    FakeInitial,
}

async fn migrate_how(
    db: &Db,
    domains: &[Domain],
    only: Option<&[&str]>,
    how: How,
) -> Result<Vec<Key>, Error> {
    let done = applied(db, true).await?;
    // The domains whose first migration was met: the others' next is
    // their first.
    let mut started: BTreeSet<String> = BTreeSet::new();
    let mut out: Vec<Key> = Vec::new();
    // What is applied: before, by this call, or by another process meanwhile.
    let mut ready: BTreeSet<Key> = done.keys().cloned().collect();
    for migration in ordered(domains)? {
        let key = (migration.domain.clone(), migration.name.clone());
        let first = started.insert(key.0.clone());
        if done.contains_key(&key) {
            continue;
        }
        if only.is_some_and(|names| !names.contains(&key.0.as_str())) {
            continue;
        }
        if let Some(missing) = migration.depends.iter().find(|d| !ready.contains(*d)) {
            return Err(failed(format!(
                "{} {} depends on {} {}, which is not applied: apply or record its domain first",
                key.0, key.1, missing.0, missing.1
            )));
        }
        let fake = match how {
            How::Run => false,
            How::Fake => true,
            How::FakeInitial => first && tables_there(db, &migration).await?,
        };
        if !fake && migration.sql.contains(TO_COMPLETE) {
            return Err(failed(format!(
                "{} {} has a step to complete ({:?}): nothing after it was applied",
                key.0, key.1, migration.path
            )));
        }
        if !apply(db, &migration, &key, fake).await? {
            ready.insert(key);
            continue;
        }
        ready.insert(key.clone());
        out.push(key);
    }
    Ok(out)
}

/// Applies one migration (records it, with `fake`) in a transaction that
/// holds the lock; `false` when another process applied it meanwhile.
async fn apply(db: &Db, migration: &Migration, key: &Key, fake: bool) -> Result<bool, Error> {
    let tx = db.begin().await?;
    tx.db().execute_sql(LOCK, &[]).await?;
    // Another process may have applied it while this one waited.
    let there: Vec<(i64,)> = tx
        .db()
        .query_sql(
            "SELECT count(*) FROM zeste_migrations WHERE domain = $1 AND name = $2",
            &[Value::Text(key.0.clone()), Value::Text(key.1.clone())],
        )
        .await?;
    if there != [(0,)] {
        return Ok(false);
    }
    if !fake {
        tx.db().batch_execute(&migration.sql).await.map_err(|e| {
            failed(format!(
                "{} {} failed, and was not applied: {e}",
                key.0, key.1
            ))
        })?;
    }
    tx.db()
        .execute_sql(
            "INSERT INTO zeste_migrations (domain, name, fingerprint) VALUES ($1, $2, $3)",
            &[
                Value::Text(key.0.clone()),
                Value::Text(key.1.clone()),
                Value::Text(fingerprint(&migration.sql)),
            ],
        )
        .await?;
    tx.commit().await?;
    Ok(true)
}

/// For tests that share a database, each in a schema of its own: the
/// extensions the domains declare, created in `public` (each once, one
/// process at a time). A migration's `CREATE EXTENSION IF NOT EXISTS`
/// run in a test's schema would put it there: the other schemas would
/// not see it, and it would go with the schema.
pub async fn extensions_in_public(db: &Db, domains: &[Domain]) -> Result<(), Error> {
    let mut names: Vec<&str> = domains
        .iter()
        .flat_map(|d| d.extensions.iter().map(String::as_str))
        .collect();
    names.sort_unstable();
    names.dedup();
    if names.is_empty() {
        return Ok(());
    }
    let mut sql = String::from("BEGIN; SELECT pg_advisory_xact_lock(7210421);");
    for name in names {
        sql.push_str(&format!(
            " CREATE EXTENSION IF NOT EXISTS \"{}\" SCHEMA public;",
            name.replace('"', "\"\"")
        ));
    }
    sql.push_str(" COMMIT;");
    db.batch_execute(&sql).await
}

/// `--fake-initial`: are the tables `migration` creates all there (it is
/// recorded), or none (it runs)? Some only is refused.
async fn tables_there(db: &Db, migration: &Migration) -> Result<bool, Error> {
    let created = created_tables(&migration.sql);
    if created.is_empty() {
        return Ok(false);
    }
    let mut there = Vec::new();
    for table in &created {
        let found: Vec<(bool,)> = db
            .query_sql(
                "SELECT to_regclass(quote_ident($1)) IS NOT NULL",
                &[Value::Text(table.clone())],
            )
            .await?;
        if found == [(true,)] {
            there.push(table.as_str());
        }
    }
    match there.len() {
        0 => Ok(false),
        n if n == created.len() => Ok(true),
        _ => Err(failed(format!(
            "{} {} creates {} tables, and the database has {} of them ({}): --fake-initial \
             records a first migration whose tables are all there, or runs one whose tables \
             none are",
            migration.domain,
            migration.name,
            created.len(),
            there.len(),
            there.join(", ")
        ))),
    }
}

/// The tables a migration's SQL creates: `CREATE TABLE "name"`.
fn created_tables(sql: &str) -> Vec<String> {
    sql.lines()
        .filter_map(|line| line.trim_start().strip_prefix("CREATE TABLE "))
        .filter_map(|rest| {
            let rest = rest
                .trim_start()
                .strip_prefix("IF NOT EXISTS ")
                .unwrap_or(rest);
            let name = rest.split(['(', ' ']).next()?.trim_matches('"');
            (!name.is_empty()).then(|| name.to_owned())
        })
        .collect()
}
