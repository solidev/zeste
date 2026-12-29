//! Permissions per object: levels, the grants of a table, the condition
//! `granted` and the levels of a page, inheritance from a parent; on
//! PostgreSQL when `ZESTE_TEST_DATABASE_URL` is set.

use zeste::prelude::*;

/// A tariff's levels, not a chain: `Region` and `Storage` side by side
/// under `Write`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
#[levels(implies(Admin => [Lead], Lead => [Write], Write => [Region, Storage],
                 Region => [Read], Storage => [Read]))]
pub enum TariffLevel {
    #[choice("ADMIN", "Tariff administrator")]
    Admin,
    Lead,
    Write,
    Region,
    Storage,
    Read,
}

/// A chain: each brings the ones after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
#[levels(chain)]
pub enum StorageLevel {
    Write,
    Read,
}

#[test]
fn levels_closed_when_the_code_compiles() {
    let lead = LevelSet::of(TariffLevel::Lead);
    assert_eq!(
        lead.iter().collect::<Vec<_>>(),
        [
            TariffLevel::Lead,
            TariffLevel::Write,
            TariffLevel::Region,
            TariffLevel::Storage,
            TariffLevel::Read
        ]
    );
    assert_eq!(
        TariffLevel::Storage.granted_by().iter().collect::<Vec<_>>(),
        [
            TariffLevel::Admin,
            TariffLevel::Lead,
            TariffLevel::Write,
            TariffLevel::Storage
        ]
    );
    assert!(!LevelSet::of(TariffLevel::Region).contains(TariffLevel::Storage));
    assert_eq!(
        StorageLevel::Read.granted_by().iter().collect::<Vec<_>>(),
        [StorageLevel::Write, StorageLevel::Read]
    );
    // An enum of choices: stored in capitals, its label given or spaced.
    assert_eq!(TariffLevel::Admin.value(), "ADMIN");
    assert_eq!(TariffLevel::Admin.label(), "Tariff administrator");
    assert_eq!(TariffLevel::Storage.value(), "STORAGE");
    assert_eq!(TariffLevel::choice("READ"), Some(TariffLevel::Read));
    // Sent as a list of small letters, in the enum's order.
    let region: LevelSet<TariffLevel> = [TariffLevel::Region].into_iter().collect();
    assert_eq!(
        serde_json::to_value(region).unwrap(),
        serde_json::json!(["region", "read"])
    );
    let mut components = zeste::api::openapi::Components::default();
    let schema = <LevelSet<StorageLevel> as zeste::JsonSchema>::schema(&mut components);
    assert_eq!(
        schema["items"]["enum"],
        serde_json::json!(["write", "read"])
    );
}

#[derive(Debug, Clone, Model)]
#[model(table = "op_tariff")]
pub struct Tariff {
    pub id: TariffId,
    pub name: String,
}

/// Who holds which level on which tariff.
#[derive(Debug, Clone, Model)]
#[model(table = "op_tariff_grant", grants(target = Tariff, levels = TariffLevel))]
pub struct TariffGrant {
    pub id: TariffGrantId,
    #[fk(Tariff, on_delete = cascade)]
    pub target_id: TariffId,
    pub user_id: Option<i64>,
    pub group_id: Option<i64>,
    #[column(max_length = 10)]
    pub permission: TariffLevel,
}

/// A tariff's storage: readable with a grant of its own, or a level on its
/// tariff.
#[derive(Debug, Clone, Model)]
#[model(table = "op_storage")]
pub struct Storage {
    pub id: StorageId,
    #[fk(Tariff, on_delete = cascade)]
    pub tariff_id: TariffId,
}

/// Its grants: by user only; a tariff's `Admin`, `Lead` or `Write`
/// gives `Write` here, its `Read` gives `Read`.
#[derive(Debug, Clone, Model)]
#[model(
    table = "op_storage_grant",
    grants(target = Storage, levels = StorageLevel,
           inherits(parent = Tariff, by = tariff_id,
                    [Admin, Lead, Write] => Write, Read => Read))
)]
pub struct StorageGrant {
    pub id: StorageGrantId,
    #[fk(Storage, on_delete = cascade)]
    pub target_id: StorageId,
    pub user_id: Option<i64>,
    #[column(max_length = 10)]
    pub permission: StorageLevel,
}

/// A user of key `id`, in the groups `groups`.
fn user(id: i64, groups: &[i64]) -> zeste::api::Identity {
    zeste::api::Identity {
        id: id.into(),
        group_ids: groups.to_vec().into(),
        ..Default::default()
    }
}

#[test]
fn granted_is_a_condition_on_the_grants() {
    let alice = user(7, &[2, 3]);
    let q = Query::<Tariff>::new().filter(Tariff::granted(&alice, TariffLevel::Write));
    let sql = q.to_sql().unwrap();
    assert_eq!(
        sql.text,
        "SELECT \"t0\".\"id\", \"t0\".\"name\"\nFROM \"op_tariff\" AS \"t0\"\nWHERE \"t0\".\"id\" IN \
         (SELECT \"t1\".\"target_id\" FROM \"op_tariff_grant\" AS \"t1\" WHERE \"t1\".\"permission\" \
         IN ($1, $2, $3) AND (\"t1\".\"user_id\" = CAST($4 AS bigint) OR \"t1\".\"group_id\" IN \
         (CAST($5 AS bigint), CAST($6 AS bigint))))"
    );
    // Nobody signed in holds nothing.
    let nobody: Option<&zeste::api::Identity> = None;
    let none = Query::<Tariff>::new().filter(Tariff::granted(&nobody, TariffLevel::Read));
    assert!(
        none.to_sql().unwrap().text.ends_with("WHERE FALSE"),
        "{:?}",
        none.to_sql()
    );
}

/// Three tariffs; Alice (7) holds `Write` on 1 by herself, her group 2
/// `Read` on 2; Bob (8) `Region` on 3; nobody anything on 4.
async fn tariffs(name: &str) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, name).await.unwrap();
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Tariff>(),
        zeste::schema::Table::of::<TariffGrant>(),
    ]))
    .await
    .unwrap();
    db.batch_execute(
        "INSERT INTO op_tariff (id, name) VALUES (1, 'a'), (2, 'b'), (3, 'c'), (4, 'd');
         INSERT INTO op_tariff_grant (target_id, user_id, group_id, permission) VALUES
           (1, 7, NULL, 'WRITE'), (2, NULL, 2, 'READ'), (3, 8, NULL, 'REGION');",
    )
    .await
    .unwrap();
    Some(db)
}

/// The tariffs `who` holds `level` on.
async fn granted(db: &Db, who: &zeste::api::Identity, level: TariffLevel) -> Vec<i64> {
    let q = Query::<Tariff>::new()
        .filter(Tariff::granted(who, level))
        .order_by([Tariff::id().asc()]);
    let rows: Vec<(TariffId,)> = db.rows(&q.select((Tariff::id(),))).await.unwrap();
    rows.into_iter().map(|(id,)| id.into_raw()).collect()
}

#[tokio::test]
async fn granted_on_postgresql() {
    let Some(db) = tariffs("zeste_op_granted").await else {
        return;
    };
    let (alice, bob) = (user(7, &[2]), user(8, &[]));
    assert_eq!(granted(&db, &alice, TariffLevel::Read).await, [1, 2]);
    assert_eq!(granted(&db, &alice, TariffLevel::Storage).await, [1]);
    assert_eq!(
        granted(&db, &alice, TariffLevel::Admin).await,
        Vec::<i64>::new()
    );
    assert_eq!(granted(&db, &bob, TariffLevel::Region).await, [3]);
    assert_eq!(
        granted(&db, &bob, TariffLevel::Storage).await,
        Vec::<i64>::new()
    );
    // Without her group, Alice loses tariff 2.
    assert_eq!(granted(&db, &user(7, &[]), TariffLevel::Read).await, [1]);
    // The keys, for a model read through its relation.
    let keys: Vec<(TariffId,)> = db
        .rows(&Tariff::granted_keys(&alice, TariffLevel::Read))
        .await
        .unwrap();
    assert_eq!(keys.len(), 2);
    // dbcheck: a stored level the enum lacks.
    db.batch_execute(
        "INSERT INTO op_tariff_grant (target_id, user_id, permission) VALUES (4, 9, 'OWNER')",
    )
    .await
    .unwrap();
    let wrong = db
        .check_choices(&[zeste::schema::Table::of::<TariffGrant>()])
        .await
        .unwrap();
    assert_eq!(wrong[0].values, [("OWNER".to_owned(), 1)]);
}

/// The tariffs, and storages: 10 and 11 on tariff 1, 20 on 2, 30 on 3,
/// 40 on 4; Bob (8) holds `Write` on storage 40 by himself.
async fn storages(name: &str) -> Option<Db> {
    let db = tariffs(name).await?;
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Storage>(),
        zeste::schema::Table::of::<StorageGrant>(),
    ]))
    .await
    .unwrap();
    db.batch_execute(
        "INSERT INTO op_storage (id, tariff_id) VALUES (10, 1), (11, 1), (20, 2), (30, 3), (40, 4);
         INSERT INTO op_storage_grant (target_id, user_id, permission) VALUES (40, 8, 'WRITE');",
    )
    .await
    .unwrap();
    Some(db)
}

/// A request's context for `who` on `db`.
fn ctx(db: &Db, who: Option<zeste::api::Identity>) -> zeste::api::Ctx {
    zeste::api::Ctx::new(db.clone(), who)
}

/// For every user, object and level: the row is in `granted` if and only if
/// the level is in `levels`.
#[tokio::test]
async fn granted_and_levels_agree() {
    let Some(db) = storages("zeste_op_agree").await else {
        return;
    };
    let users = [user(7, &[2]), user(8, &[]), user(9, &[2]), user(10, &[])];
    let tariff_ids: Vec<TariffId> = (1..=4).map(TariffId::new).collect();
    let storage_ids: Vec<StorageId> = [10, 11, 20, 30, 40].map(StorageId::new).to_vec();
    for who in &users {
        let c = ctx(&db, Some(who.clone()));
        let levels = Tariff::levels(&c, &tariff_ids).await.unwrap();
        for level in TariffLevel::ALL {
            let rows = granted(&db, who, *level).await;
            for id in &tariff_ids {
                let has = levels.get(id).is_some_and(|l| l.contains(*level));
                assert_eq!(
                    rows.contains(&id.into_raw()),
                    has,
                    "{who:?} {level:?} {id:?}"
                );
            }
        }
        let levels = Storage::levels(&c, &storage_ids).await.unwrap();
        for level in StorageLevel::ALL {
            let q = Query::<Storage>::new().filter(Storage::granted(who, *level));
            let rows: Vec<(StorageId,)> = db.rows(&q.select((Storage::id(),))).await.unwrap();
            for id in &storage_ids {
                let has = levels.get(id).is_some_and(|l| l.contains(*level));
                assert_eq!(rows.contains(&(*id,)), has, "{who:?} {level:?} {id:?}");
            }
        }
    }
    // What the cases give: Alice writes on tariff 1's storages, reads
    // tariff 2's through her group; Bob's `Region` on tariff 3 brings
    // `Read`, which reads its storage; he writes storage 40 by his own
    // grant.
    let alice = ctx(&db, Some(user(7, &[2])));
    let mine = Storage::levels(&alice, &storage_ids).await.unwrap();
    let names = |id: i64| {
        mine.get(&StorageId::new(id))
            .map(|l| serde_json::to_value(l).unwrap())
    };
    assert_eq!(names(10), Some(serde_json::json!(["write", "read"])));
    assert_eq!(names(20), Some(serde_json::json!(["read"])));
    assert_eq!(names(30), None);
    let bob = ctx(&db, Some(user(8, &[])));
    let his = Storage::levels(&bob, &storage_ids).await.unwrap();
    assert!(his[&StorageId::new(30)].contains(StorageLevel::Read));
    assert!(his[&StorageId::new(40)].contains(StorageLevel::Write));
    // The superuser holds every level; nobody signed in none.
    let root = zeste::api::Identity {
        is_superuser: true,
        ..user(1, &[])
    };
    let all = Tariff::levels(&ctx(&db, Some(root)), &tariff_ids)
        .await
        .unwrap();
    assert_eq!(all[&TariffId::new(4)], LevelSet::all());
    assert!(
        Tariff::levels(&ctx(&db, None), &tariff_ids)
            .await
            .unwrap()
            .is_empty()
    );
}

/// A tariff and the levels the user holds on it.
#[zeste::serializer(model = Tariff, fields(id, name))]
pub struct TariffOut {
    #[computed(levels = Tariff)]
    pub user_level: Option<LevelSet<TariffLevel>>,
}

/// The tariffs the user may read: a mode on `granted`.
#[derive(zeste::Resource)]
#[resource(model = Tariff, path = "tariffs", out = TariffOut,
           query = Query::new().filter(Tariff::granted(user, TariffLevel::Read)))]
#[rule(authenticated)]
#[ordering(by(id), default("id"))]
pub struct TariffResource;

/// Counts the statements that read the levels of a page.
#[derive(Default)]
struct LevelReads(std::sync::atomic::AtomicUsize);

impl zeste::db::observe::Observe for LevelReads {
    fn statement(&self, statement: &zeste::db::observe::Statement<'_>) {
        if statement.sql.starts_with("SELECT g.") {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

#[tokio::test]
async fn a_resource_on_granted_sends_the_levels() {
    let app = zeste::Application::new("Grants", "1")
        .api(zeste::api::Api::new("grants").resource::<TariffResource>());
    let Some(db) = tariffs("zeste_op_resource").await else {
        return;
    };
    let reads = std::sync::Arc::new(LevelReads::default());
    db.observe(reads.clone());
    let client = zeste::testing::Client::new(&app, &db).as_identity(user(7, &[2]));
    let answer = client.get("/tariffs").send().await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    let body = answer.json();
    let rows = body.get("results").unwrap_or(&body);
    assert_eq!(
        *rows,
        serde_json::json!([
            {"id": 1, "name": "a", "user_level": ["write", "region", "storage", "read"]},
            {"id": 2, "name": "b", "user_level": ["read"]},
        ])
    );
    // One query for the levels of the whole page.
    assert_eq!(reads.0.load(std::sync::atomic::Ordering::SeqCst), 1);
    // Outside the mode, an object does not exist.
    assert_eq!(client.get("/tariffs/3").send().await.status(), 404);
}

/// `zeste check` warns of a cache shared on granted objects, without
/// refusing it.
#[cfg(feature = "cache")]
#[test]
fn check_warns_of_a_shared_cache_on_granted_objects() {
    use std::time::Duration;
    use zeste::cache::{By, Cache};
    let tables = || {
        vec![
            zeste::schema::Table::of::<Tariff>(),
            zeste::schema::Table::of::<TariffGrant>(),
        ]
    };
    let app = |by: By| {
        zeste::Application::new("Grants", "1")
            .models(zeste::db::migrations::Domain::new(
                "op",
                "/nowhere",
                tables(),
            ))
            .api(zeste::api::Api::new("grants").resource::<TariffResource>())
            .with(Cache::memory().resource_by::<TariffResource>(Duration::from_secs(60), by))
    };
    assert_eq!(
        app(By::Groups).plugin_warnings(),
        [
            "/tariffs: its answers are kept by groups, but its objects are granted per user \
          (`grants(..)`): is the answer the same for every user who shares it?"
        ]
    );
    assert!(app(By::User).plugin_warnings().is_empty());
    assert!(app(By::Groups).plugin_problems().is_empty());
    // Checked by the application: no warning.
    let checked = zeste::Application::new("Grants", "1")
        .models(zeste::db::migrations::Domain::new(
            "op",
            "/nowhere",
            tables(),
        ))
        .api(zeste::api::Api::new("grants").resource::<TariffResource>())
        .with(
            Cache::memory().config::<TariffResource>(zeste::cache::Config {
                ttl: Duration::from_secs(60),
                by: By::Groups,
                checked: true,
            }),
        );
    assert!(checked.plugin_warnings().is_empty());
}
