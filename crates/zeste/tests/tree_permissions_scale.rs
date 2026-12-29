//! The cost of grants that walk a tree at a document manager's three sizes
//! (765, 8,400 and 58,500 folders, three spaces): a reader of a whole space
//! (a space grant) and an editor of a few folders, each a page of 50
//! folders, its count, and the levels of the page. Run by hand,
//! `ZESTE_TREE_SCALE=1` (and `ZESTE_TEST_DATABASE_URL`), with
//! `--release --nocapture`; it prints the times and asserts nothing about
//! them.

use std::time::Instant;

use zeste::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
#[levels(chain)]
pub enum Role {
    Manager,
    Editor,
    Viewer,
}

#[derive(Debug, Clone, Model)]
#[model(table = "ts_space")]
pub struct Space {
    pub id: SpaceId,
}

#[derive(Debug, Clone, Model)]
#[model(table = "ts_space_grant", grants(target = Space, levels = Role))]
pub struct SpaceGrant {
    pub id: SpaceGrantId,
    #[fk(Space)]
    pub target_id: SpaceId,
    pub user_id: Option<i64>,
    #[column(max_length = 10)]
    pub permission: Role,
}

#[derive(Debug, Clone, Model)]
#[model(table = "ts_folder", tree = "parent_id")]
pub struct Folder {
    pub id: FolderId,
    #[fk(Space)]
    pub space_id: SpaceId,
    #[fk(Folder)]
    pub parent_id: Option<FolderId>,
    pub restricted: bool,
}

#[derive(Debug, Clone, Model)]
#[model(
    table = "ts_folder_grant",
    grants(target = Folder, levels = Role, down(cut = restricted, keeps = [Manager]),
           inherits(parent = Space, by = space_id,
                    Manager => Manager, Editor => Editor, Viewer => Viewer))
)]
#[index(on(user_id))]
pub struct FolderGrant {
    pub id: FolderGrantId,
    #[fk(Folder)]
    pub target_id: FolderId,
    pub user_id: Option<i64>,
    #[column(max_length = 10)]
    pub permission: Role,
}

/// `n` folders: 30 roots (ten a space), each other one under `id / 4`;
/// one in ten restricted; the space of its root.
async fn deployment(db: &Db, n: i64) {
    db.batch_execute(&format!(
        "TRUNCATE ts_folder_grant, ts_space_grant, ts_folder, ts_space;
         INSERT INTO ts_space (id) VALUES (1), (2), (3);
         INSERT INTO ts_folder (id, space_id, parent_id, restricted)
           SELECT i, 1, CASE WHEN i <= 30 THEN NULL ELSE i / 4 END,
                  i % 10 = 0
           FROM generate_series(1, {n}) i;
         WITH RECURSIVE r(id, space) AS (
           SELECT id, id % 3 + 1 FROM ts_folder WHERE parent_id IS NULL
           UNION ALL SELECT f.id, r.space FROM ts_folder f JOIN r ON f.parent_id = r.id)
         UPDATE ts_folder f SET space_id = r.space FROM r WHERE r.id = f.id;
         INSERT INTO ts_space_grant (target_id, user_id, permission) VALUES (1, 1, 'VIEWER');
         INSERT INTO ts_folder_grant (target_id, user_id, permission)
           SELECT i, 2, 'EDITOR' FROM generate_series(31, {n}, {n} / 5) i;
         ANALYZE;"
    ))
    .await
    .unwrap();
}

fn user(id: i64) -> zeste::api::Identity {
    zeste::api::Identity {
        id: id.into(),
        ..Default::default()
    }
}

/// A page of 50, its count and its levels, in milliseconds.
async fn timed(db: &Db, who: &zeste::api::Identity) -> (f64, f64, f64, i64) {
    let q = Query::<Folder>::new()
        .filter(Folder::granted(who, Role::Viewer))
        .order_by([Folder::id().asc()]);
    let started = Instant::now();
    let page: Vec<(FolderId,)> = db
        .rows(&q.clone().limit(50).select((Folder::id(),)))
        .await
        .unwrap();
    let list = started.elapsed().as_secs_f64() * 1000.0;
    let started = Instant::now();
    let count = db.count(&q).await.unwrap();
    let counted = started.elapsed().as_secs_f64() * 1000.0;
    let ids: Vec<FolderId> = page.into_iter().map(|(id,)| id).collect();
    let ctx = zeste::api::Ctx::new(db.clone(), Some(who.clone()));
    let started = Instant::now();
    let _ = Folder::levels(&ctx, &ids).await.unwrap();
    let levels = started.elapsed().as_secs_f64() * 1000.0;
    (list, counted, levels, count)
}

#[tokio::test]
async fn scale_of_a_document_manager() {
    if std::env::var("ZESTE_TREE_SCALE").is_err() {
        return;
    }
    let url = zeste::db::testing::database_url().expect("ZESTE_TEST_DATABASE_URL");
    let db = Db::connect_fresh_schema(&url, "zeste_tree_scale")
        .await
        .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Space>(),
        zeste::schema::Table::of::<SpaceGrant>(),
        zeste::schema::Table::of::<Folder>(),
        zeste::schema::Table::of::<FolderGrant>(),
    ]))
    .await
    .unwrap();
    println!("| folders | who | reached | page of 50 | count | levels of the page |");
    println!("| --- | --- | --- | --- | --- | --- |");
    for n in [765, 8_400, 58_500] {
        deployment(&db, n).await;
        for (name, who) in [
            ("a space's reader", user(1)),
            ("an editor of 5 folders", user(2)),
        ] {
            // Warm once, then measured.
            let _ = timed(&db, &who).await;
            let (list, count, levels, reached) = timed(&db, &who).await;
            println!(
                "| {n} | {name} | {reached} | {list:.1} ms | {count:.1} ms | {levels:.1} ms |"
            );
        }
    }
}
