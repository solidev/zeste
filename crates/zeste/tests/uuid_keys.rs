//! Models keyed by a UUID wherever a key goes: a tree walked down and up,
//! many-to-many links read and written, a deletion that follows the keys,
//! object permissions granted to a user and a group keyed by UUIDs, a
//! GeoJSON feature. On PostgreSQL when `ZESTE_TEST_DATABASE_URL` is set.

use std::collections::BTreeSet;

use zeste::db::types::Uuid;
use zeste::prelude::*;
use zeste::query::{GroupKeys, UserKey};

/// What a folder's grants give.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Levels)]
#[levels(chain)]
pub enum Role {
    Editor,
    Viewer,
}

#[derive(Debug, Clone, Model)]
#[model(table = "uk_tag", key = Uuid)]
pub struct Tag {
    pub id: TagId,
    #[column(max_length = 20)]
    pub name: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "uk_folder", key = Uuid, tree = "parent_id")]
#[m2m(name = tags, model = Tag, through = "uk_folder_tags", from = "folder_id", to = "tag_id")]
pub struct Folder {
    pub id: FolderId,
    #[fk(Folder, on_delete = cascade)]
    pub parent_id: Option<FolderId>,
    #[column(max_length = 20)]
    pub name: String,
}

/// Grants of folders to users and groups keyed by UUIDs.
#[derive(Debug, Clone, Model)]
#[model(table = "uk_folder_grant", key = Uuid, grants(target = Folder, levels = Role))]
pub struct FolderGrant {
    pub id: FolderGrantId,
    #[fk(Folder, on_delete = cascade)]
    pub target_id: FolderId,
    pub user_id: Option<Uuid>,
    pub group_id: Option<Uuid>,
    #[column(max_length = 10)]
    pub permission: Role,
}

/// A UUID written in the test as a number: `u(3)`.
fn u(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn folder(n: u128) -> FolderId {
    FolderId::new(u(n))
}

/// A fresh schema with the tables, and a tree:
///
/// ```text
/// 1 root ── 2 child ── 3 leaf
///        └─ 4 other
/// ```
async fn schema(name: &str) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, name).await.unwrap();
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Tag>(),
        zeste::schema::Table::of::<Folder>(),
        zeste::schema::Table::of::<FolderGrant>(),
    ]))
    .await
    .unwrap();
    let id = |n: u128| format!("'{}'", u(n));
    db.batch_execute(&format!(
        "INSERT INTO uk_folder (id, parent_id, name) VALUES
           ({}, NULL, 'root'), ({}, {}, 'child'), ({}, {}, 'leaf'), ({}, {}, 'other');
         INSERT INTO uk_tag (id, name) VALUES ({}, 'red'), ({}, 'blue');",
        id(1),
        id(2),
        id(1),
        id(3),
        id(2),
        id(4),
        id(1),
        id(101),
        id(102),
    ))
    .await
    .unwrap();
    Some(db)
}

/// The folders a condition keeps, by the number of their UUID.
async fn kept(db: &Db, cond: Cond) -> BTreeSet<u128> {
    let q = Query::<Folder>::new().filter(cond).select((Folder::id(),));
    let rows: Vec<(FolderId,)> = db.rows(&q).await.unwrap();
    rows.into_iter()
        .map(|(id,)| id.into_raw().as_u128())
        .collect()
}

#[tokio::test]
async fn a_tree_keyed_by_uuids() {
    let Some(db) = schema("zeste_uk_tree").await else {
        return;
    };
    let set = |ids: &[u128]| ids.iter().copied().collect::<BTreeSet<u128>>();
    let below = Folder::id().in_sub(Folder::subtree(folder(2)));
    assert_eq!(kept(&db, below).await, set(&[2, 3]));
    let above = Folder::id().in_sub(Folder::ancestry(vec![folder(3)]));
    assert_eq!(kept(&db, above).await, set(&[1, 2, 3]));
    // A raw UUID starts a walk as well as a typed key.
    let raw = Folder::id().in_sub(Folder::subtree(u(1)).without_self());
    assert_eq!(kept(&db, raw).await, set(&[2, 3, 4]));
    // Paths: the root first.
    let paths = Folder::paths(&db, [folder(3)], Folder::name())
        .await
        .unwrap();
    let names: Vec<&str> = paths[&folder(3)].iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(names, ["root", "child", "leaf"]);
}

#[tokio::test]
async fn links_keyed_by_uuids() {
    let Some(db) = schema("zeste_uk_links").await else {
        return;
    };
    let (red, blue) = (TagId::new(u(101)), TagId::new(u(102)));
    assert!(db.link(&FOLDER_TAGS, folder(1), red).await.unwrap());
    assert!(
        !db.link(&FOLDER_TAGS, folder(1), red).await.unwrap(),
        "once"
    );
    assert!(db.link(&FOLDER_TAGS, folder(1), blue).await.unwrap());
    assert!(db.link(&FOLDER_TAGS, folder(2), blue).await.unwrap());
    let ids = db
        .load_m2m_ids(&FOLDER_TAGS, [folder(1), folder(2), folder(3)], false)
        .await
        .unwrap();
    assert_eq!(ids[&folder(1)], [red, blue]);
    assert_eq!(ids[&folder(2)], [blue]);
    assert!(ids[&folder(3)].is_empty());
    let tags = db
        .load_m2m(Query::<Tag>::new(), &FOLDER_TAGS, [folder(1)])
        .await
        .unwrap();
    let mut names: Vec<String> = tags[&folder(1)].iter().map(|t| t.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["blue", "red"]);
    assert!(db.unlink(&FOLDER_TAGS, folder(1), red).await.unwrap());
    let ids = db
        .load_m2m_ids_in(Query::<Tag>::new(), &FOLDER_TAGS, [folder(1)])
        .await
        .unwrap();
    assert_eq!(ids[&folder(1)], [blue]);
}

#[tokio::test]
async fn a_deletion_follows_uuid_keys() {
    let Some(db) = schema("zeste_uk_cascade").await else {
        return;
    };
    let schema = [
        zeste::schema::Table::of::<Tag>(),
        zeste::schema::Table::of::<Folder>(),
        zeste::schema::Table::of::<FolderGrant>(),
    ];
    db.link(&FOLDER_TAGS, folder(3), TagId::new(u(101)))
        .await
        .unwrap();
    let gone = zeste::api::delete::cascade(&db, &schema, "uk_folder", vec![folder(2)])
        .await
        .unwrap();
    assert_eq!(gone.count, 3, "{gone:?}");
    assert_eq!(kept(&db, Cond::Const(true)).await, BTreeSet::from([1, 4]));
    assert!(
        zeste::api::delete::used(&db, &schema, "uk_tag", TagId::new(u(102)))
            .await
            .map(|used| !used)
            .unwrap()
    );
}

#[tokio::test]
async fn grants_to_uuid_users_and_groups() {
    let Some(db) = schema("zeste_uk_grants").await else {
        return;
    };
    db.batch_execute(&format!(
        "INSERT INTO uk_folder_grant (id, target_id, user_id, group_id, permission) VALUES
           (gen_random_uuid(), '{}', '{}', NULL, 'EDITOR'),
           (gen_random_uuid(), '{}', NULL, '{}', 'VIEWER');",
        u(2),
        u(900),
        u(4),
        u(950),
    ))
    .await
    .unwrap();
    let user = zeste::api::Identity {
        id: UserKey::Uuid(u(900)),
        group_ids: GroupKeys::Uuid(vec![u(950)]),
        ..Default::default()
    };
    let set = |ids: &[u128]| ids.iter().copied().collect::<BTreeSet<u128>>();
    assert_eq!(
        kept(&db, Folder::granted(&user, Role::Editor)).await,
        set(&[2])
    );
    assert_eq!(
        kept(&db, Folder::granted(&user, Role::Viewer)).await,
        set(&[2, 4])
    );
    // Another user, no group: nothing.
    let other = zeste::api::Identity {
        id: UserKey::Uuid(u(901)),
        ..Default::default()
    };
    assert!(
        kept(&db, Folder::granted(&other, Role::Viewer))
            .await
            .is_empty()
    );
}

#[test]
fn a_user_key_and_a_feature() {
    let key = UserKey::Uuid(u(7));
    assert_eq!(key.key::<FolderId>(), Some(folder(7)));
    assert_eq!(key.key::<i64>(), None);
    assert_eq!(UserKey::parse(&key.to_string()), Some(key));
    assert_eq!(UserKey::parse("12"), Some(UserKey::Int(12)));
    assert_eq!(serde_json::to_value(UserKey::Int(3)).unwrap(), 3);
    let feature = zeste::db::geo::Feature::new(folder(7), None::<zeste::db::geo::Geometry>);
    assert_eq!(feature.id, Some(serde_json::json!(u(7).to_string())));
}

/// `bulk_restore` keeps the uuids given: no version 7 made in their place.
#[tokio::test]
async fn uuids_are_restored() {
    let Some(db) = schema("zeste_uk_restore").await else {
        return;
    };
    let tag = |n: u128, name: &str| Tag {
        id: TagId::new(u(n)),
        name: name.into(),
    };
    let tags = [tag(101, "crimson"), tag(103, "green")];
    assert_eq!(db.bulk_restore(&tags).await.unwrap(), 2);
    let stored = Query::<Tag>::new().order_by([Tag::id().asc()]);
    let stored: Vec<(TagId, String)> = db
        .all(&stored)
        .await
        .unwrap()
        .into_iter()
        .map(|t| (t.id, t.name))
        .collect();
    let expected = [(101, "crimson"), (102, "blue"), (103, "green")];
    assert_eq!(stored, expected.map(|(n, s)| (TagId::new(u(n)), s.into())));
}
