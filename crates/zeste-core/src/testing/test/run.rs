//! What `#[zeste::test]` calls: `__run`, the test's runtime, and the
//! databases it gives a test: `__pinned`, a transaction on the binary's
//! shared schema (prepared once, under a lock, named by a fingerprint of
//! the migrations and seed), `__schema`, a schema of the test's own.

use std::future::Future;

use zeste_api::Application;
use zeste_db::Db;

use super::Test;

/// Runs a test's future, as `#[tokio::test]` does.
#[doc(hidden)]
#[allow(clippy::expect_used, reason = "a test's runtime")]
pub fn __run<T>(future: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime for the test")
        .block_on(future)
}

/// The schemas this process prepared (migrated, seeded), by name.
static PREPARED: tokio::sync::Mutex<Vec<String>> = tokio::sync::Mutex::const_new(Vec::new());

/// What makes the shared schema another: the migrations, the seed.
fn fingerprint(app: &Application, seed: Option<&str>) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut add = |text: &str| {
        for byte in text.bytes().chain([0xff]) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for domain in app.migrations() {
        add(&domain.name);
        match &domain.embedded {
            Some((migrations, index)) => {
                for (name, sql) in migrations.iter() {
                    add(name);
                    add(sql);
                }
                add(index);
            }
            None => add(&format!("{:?}", domain.dir)),
        }
    }
    add(seed.unwrap_or(""));
    hash
}

/// A name PostgreSQL takes: lower case, `_` for the rest, 63 bytes.
fn identifier(parts: &[&str], hash: u64) -> String {
    let clean: String = parts
        .join("_")
        .chars()
        .map(|c| match c.is_ascii_alphanumeric() {
            true => c.to_ascii_lowercase(),
            false => '_',
        })
        .collect();
    let suffix = format!("_{:08x}", hash as u32);
    let room = 63 - "zeste_test_".len() - suffix.len();
    let clean = &clean[..clean.len().min(room)];
    format!("zeste_test_{clean}{suffix}")
}

#[track_caller]
fn expect<T, E: std::fmt::Display>(result: Result<T, E>, doing: &str) -> T {
    result.unwrap_or_else(|error| panic!("{doing}: {error}"))
}

/// `#[zeste::test]`: a transaction on the test binary's shared schema,
/// migrated and seeded by the first test that needs it. `None` when the
/// tests on PostgreSQL are skipped on purpose.
#[doc(hidden)]
pub async fn __pinned(
    app: Application,
    binary: &str,
    seed: Option<&'static str>,
    fixtures: &[&'static str],
) -> Option<Test> {
    let url = zeste_db::testing::database_url()?;
    let schema = identifier(&[binary], fingerprint(&app, seed));
    {
        let mut prepared = PREPARED.lock().await;
        if !prepared.contains(&schema) {
            prepare(&app, &url, &schema, binary, seed, &prepared).await;
            prepared.push(schema.clone());
        }
    }
    let db = expect(Db::pinned(&url, &schema).await, "the test's connection");
    for sql in fixtures {
        expect(db.batch_execute(sql).await, "a fixture");
    }
    Some(Test::new(app, db))
}

/// Migrates and seeds the shared schema, unless a run before left it
/// ready (the same migrations and seed: the same name), under a lock
/// other test processes wait on. The schemas of earlier migrations are
/// dropped.
async fn prepare(
    app: &Application,
    url: &str,
    schema: &str,
    binary: &str,
    seed: Option<&str>,
    prepared: &[String],
) {
    let admin = expect(Db::connect(url), "the tests' database");
    let lock = expect(admin.begin().await, "a transaction for the lock");
    expect(
        lock.db()
            .execute_sql(
                "SELECT pg_advisory_xact_lock(hashtext($1))",
                &[zeste_query::Value::Text(schema.to_owned())],
            )
            .await,
        "the lock of the shared schema",
    );
    if !is_ready(&admin, schema).await {
        build_shared(app, url, schema, seed).await;
    }
    drop_earlier(&admin, schema, binary, prepared).await;
    expect(lock.commit().await, "the lock, released");
}

/// Whether the shared schema was left ready by a run before: it has its
/// mark, the table `zeste_test_ready`, written last.
async fn is_ready(admin: &Db, schema: &str) -> bool {
    let ready: Vec<(Option<String>,)> = expect(
        admin
            .query_sql(
                "SELECT CAST(to_regclass($1) AS text)",
                &[zeste_query::Value::Text(format!(
                    "{schema}.zeste_test_ready"
                ))],
            )
            .await,
        "the shared schema's state",
    );
    ready.first().and_then(|r| r.0.as_ref()).is_some()
}

/// The shared schema made again, migrated, seeded, then marked ready.
async fn build_shared(app: &Application, url: &str, schema: &str, seed: Option<&str>) {
    let db = expect(
        Db::connect_fresh_schema(url, schema).await,
        "the shared schema",
    );
    expect(
        zeste_db::migrations::extensions_in_public(&db, app.migrations()).await,
        "the extensions",
    );
    expect(
        zeste_db::migrations::migrate(&db, app.migrations(), false).await,
        "the migrations",
    );
    if let Some(seed) = seed {
        expect(db.batch_execute(seed).await, "the seed");
    }
    expect(
        db.batch_execute("CREATE TABLE zeste_test_ready ()").await,
        "the shared schema's mark",
    );
}

/// Drops the schemas of this binary's earlier migrations or seeds; not
/// those of another application of its tests, prepared by this process.
async fn drop_earlier(admin: &Db, schema: &str, binary: &str, prepared: &[String]) {
    let prefix = identifier(&[binary], 0);
    let prefix = &prefix[..prefix.len() - 8];
    let old: Vec<(String,)> = expect(
        admin
            .query_sql(
                "SELECT CAST(schema_name AS text) FROM information_schema.schemata \
                 WHERE starts_with(schema_name, $1) AND length(schema_name) = $2 \
                 AND schema_name <> $3",
                &[
                    zeste_query::Value::Text(prefix.to_owned()),
                    zeste_query::Value::Int(schema.len() as i64),
                    zeste_query::Value::Text(schema.to_owned()),
                ],
            )
            .await,
        "the earlier shared schemas",
    );
    for (old,) in old.into_iter().filter(|(old,)| !prepared.contains(old)) {
        let _ = admin
            .batch_execute(&format!("DROP SCHEMA IF EXISTS {old} CASCADE"))
            .await;
    }
}

/// `#[zeste::test(schema)]`: a schema of the test's own, migrated and
/// seeded (Django's `TransactionTestCase`): what commits, runs
/// concurrently or spawns tasks that write. Kept after the test, to look
/// at; made again at its next run.
#[doc(hidden)]
pub async fn __schema(
    app: Application,
    binary: &str,
    test: &str,
    seed: Option<&'static str>,
    fixtures: &[&'static str],
) -> Option<Test> {
    let url = zeste_db::testing::database_url()?;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in format!("{binary}::{test}").bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let schema = identifier(&[binary, test], hash);
    let db = expect(
        Db::connect_fresh_schema(&url, &schema).await,
        "the test's schema",
    );
    expect(
        zeste_db::migrations::extensions_in_public(&db, app.migrations()).await,
        "the extensions",
    );
    expect(
        zeste_db::migrations::migrate(&db, app.migrations(), false).await,
        "the migrations",
    );
    if let Some(seed) = seed {
        expect(db.batch_execute(seed).await, "the seed");
    }
    for sql in fixtures {
        expect(db.batch_execute(sql).await, "a fixture");
    }
    let mut test = Test::new(app, db);
    test.schema = Some(schema);
    Some(test)
}
