//! Grants that walk down a tree: a document manager's model, spaces holding
//! trees of folders, a folder `restricted` cutting what comes from above
//! except a manager's. On PostgreSQL when `ZESTE_TEST_DATABASE_URL` is set.
//!
//! - the cases a document manager expects of reading: a group's space
//!   (`storages_space`), the folders above a grant only passed through
//!   (`navigate_only`), a manager past the cuts
//!   (`manager_keeps_restricted`), nothing without a grant (`fail_closed`);
//! - a differential test: generated trees, cuts and grants, and for every
//!   user, folder and level, `granted`, `levels` and `navigable` against a
//!   reference resolver written here, which walks the tree from the top.

use std::collections::{BTreeSet, HashMap};

use zeste::prelude::*;

/// The roles: each brings the ones after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Levels)]
#[levels(chain)]
pub enum Role {
    Manager,
    Editor,
    Viewer,
}

#[derive(Debug, Clone, Model)]
#[model(table = "tp_space")]
pub struct Space {
    pub id: SpaceId,
}

#[derive(Debug, Clone, Model)]
#[model(table = "tp_space_grant", grants(target = Space, levels = Role))]
pub struct SpaceGrant {
    pub id: SpaceGrantId,
    #[fk(Space, on_delete = cascade)]
    pub target_id: SpaceId,
    pub user_id: Option<i64>,
    pub group_id: Option<i64>,
    #[column(max_length = 10)]
    pub permission: Role,
}

#[derive(Debug, Clone, Model)]
#[model(table = "tp_folder", tree = "parent_id")]
pub struct Folder {
    pub id: FolderId,
    #[fk(Space, on_delete = cascade)]
    pub space_id: SpaceId,
    #[fk(Folder, on_delete = cascade)]
    pub parent_id: Option<FolderId>,
    pub restricted: bool,
}

/// A folder's grants walk down the tree; a restricted folder lets a
/// manager's through only; a space's grants enter at its roots.
#[derive(Debug, Clone, Model)]
#[model(
    table = "tp_folder_grant",
    grants(target = Folder, levels = Role,
           down(cut = restricted, keeps = [Manager]),
           inherits(parent = Space, by = space_id,
                    Manager => Manager, Editor => Editor, Viewer => Viewer))
)]
pub struct FolderGrant {
    pub id: FolderGrantId,
    #[fk(Folder, on_delete = cascade)]
    pub target_id: FolderId,
    pub user_id: Option<i64>,
    pub group_id: Option<i64>,
    #[column(max_length = 10)]
    pub permission: Role,
}

const ROLES: [Role; 3] = [Role::Manager, Role::Editor, Role::Viewer];

/// A user of key `id`, in the groups `groups`.
fn user(id: i64, groups: &[i64]) -> zeste::api::Identity {
    zeste::api::Identity {
        id: id.into(),
        group_ids: groups.to_vec().into(),
        ..Default::default()
    }
}

/// A fresh schema with the four tables.
async fn schema(name: &str) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, name).await.unwrap();
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Space>(),
        zeste::schema::Table::of::<SpaceGrant>(),
        zeste::schema::Table::of::<Folder>(),
        zeste::schema::Table::of::<FolderGrant>(),
    ]))
    .await
    .unwrap();
    Some(db)
}

/// The folders a condition keeps, sorted.
async fn kept(db: &Db, cond: Cond) -> BTreeSet<i64> {
    let q = Query::<Folder>::new().filter(cond).select((Folder::id(),));
    let rows: Vec<(FolderId,)> = db.rows(&q).await.unwrap();
    rows.into_iter().map(|(id,)| id.into_raw()).collect()
}

/// The cases `storages_space`, `navigate_only`, `manager_keeps_restricted`
/// and `fail_closed`, on one tree:
///
/// ```text
/// space 1 (group 50 "storages": Viewer)
/// ├── 1 Open ── 2 Deep ── 3 Leaf (user 9: Viewer)
/// ├── 4 Site A (restricted; group 51 "storage:a": Editor) ── 5 A1
/// └── 6 Site B (restricted; group 52 "storage:b": Viewer)
/// space 2
/// └── 7 Other (user 8: Manager) ── 8 Locked (restricted) ── 9 Inside
/// ```
#[tokio::test]
async fn document_manager_cases() {
    let Some(db) = schema("zeste_tp_cases").await else {
        return;
    };
    db.batch_execute(
        "INSERT INTO tp_space (id) VALUES (1), (2);
         INSERT INTO tp_folder (id, space_id, parent_id, restricted) VALUES
           (1, 1, NULL, false), (2, 1, 1, false), (3, 1, 2, false),
           (4, 1, NULL, true), (5, 1, 4, false), (6, 1, NULL, true),
           (7, 2, NULL, false), (8, 2, 7, true), (9, 2, 8, false);
         INSERT INTO tp_space_grant (target_id, group_id, permission) VALUES (1, 50, 'VIEWER');
         INSERT INTO tp_folder_grant (target_id, user_id, group_id, permission) VALUES
           (4, NULL, 51, 'EDITOR'), (6, NULL, 52, 'VIEWER'), (3, 9, NULL, 'VIEWER'),
           (7, 8, NULL, 'MANAGER');",
    )
    .await
    .unwrap();
    let set = |ids: &[i64]| ids.iter().copied().collect::<BTreeSet<i64>>();
    // storages_space: the space's open folders, not Site A nor Site B.
    let storages = user(1, &[50]);
    assert_eq!(
        kept(&db, Folder::granted(&storages, Role::Viewer)).await,
        set(&[1, 2, 3])
    );
    // A member of storage:a sees and edits Site A and below.
    let site_a = user(2, &[50, 51]);
    assert_eq!(
        kept(&db, Folder::granted(&site_a, Role::Editor)).await,
        set(&[4, 5])
    );
    assert_eq!(
        kept(&db, Folder::granted(&site_a, Role::Viewer)).await,
        set(&[1, 2, 3, 4, 5])
    );
    // navigate_only: a grant on a deep folder shows its ancestors only.
    let deep = user(9, &[]);
    assert_eq!(
        kept(&db, Folder::granted(&deep, Role::Viewer)).await,
        set(&[3])
    );
    assert_eq!(kept(&db, Folder::navigable(&deep)).await, set(&[1, 2]));
    // manager_keeps_restricted: a manager above opens a restricted child.
    let manager = user(8, &[]);
    assert_eq!(
        kept(&db, Folder::granted(&manager, Role::Manager)).await,
        set(&[7, 8, 9])
    );
    // fail_closed: nobody signed in reads nothing.
    let nobody: Option<&zeste::api::Identity> = None;
    assert!(
        kept(&db, Folder::granted(&nobody, Role::Viewer))
            .await
            .is_empty()
    );
    // The levels of a page say the same; `holds` for one folder.
    let ctx = zeste::api::Ctx::new(db.clone(), Some(site_a.clone()));
    let ids: Vec<FolderId> = (1..=9).map(FolderId::new).collect();
    let levels = Folder::levels(&ctx, &ids).await.unwrap();
    assert!(levels[&FolderId::new(5)].contains(Role::Editor));
    assert!(!levels[&FolderId::new(1)].contains(Role::Editor));
    assert!(!levels.contains_key(&FolderId::new(6)));
    assert!(
        Folder::holds(&ctx, FolderId::new(4), Role::Editor)
            .await
            .unwrap()
    );
    assert!(
        !Folder::holds(&ctx, FolderId::new(6), Role::Viewer)
            .await
            .unwrap()
    );
}

/// A small generator: the same trees on every run.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

/// A generated deployment: folders `(id, space, parent, restricted)`,
/// grants `(space or folder, user or group, role)`.
struct Fixture {
    folders: Vec<(i64, i64, Option<i64>, bool)>,
    space_grants: Vec<(i64, Option<i64>, Option<i64>, Role)>,
    folder_grants: Vec<(i64, Option<i64>, Option<i64>, Role)>,
}

fn fixture(seed: u64) -> Fixture {
    let mut r = Lcg(seed);
    let mut folders = Vec::new();
    for id in 1..=60_i64 {
        let space = 1 + r.next(2) as i64;
        let parents: Vec<i64> = folders
            .iter()
            .filter(|f: &&(i64, i64, Option<i64>, bool)| f.1 == space)
            .map(|f| f.0)
            .collect();
        let parent = match (parents.is_empty(), r.next(4)) {
            (true, _) | (_, 0) => None,
            _ => Some(parents[r.next(parents.len() as u64) as usize]),
        };
        folders.push((id, space, parent, r.next(5) == 0));
    }
    let who = |r: &mut Lcg| match r.next(2) {
        0 => (Some(1 + r.next(4) as i64), None),
        _ => (None, Some(10 + r.next(3) as i64)),
    };
    let mut space_grants = Vec::new();
    for _ in 0..4 {
        let (u, g) = who(&mut r);
        space_grants.push((1 + r.next(2) as i64, u, g, ROLES[r.next(3) as usize]));
    }
    let mut folder_grants = Vec::new();
    for _ in 0..25 {
        let (u, g) = who(&mut r);
        folder_grants.push((1 + r.next(60) as i64, u, g, ROLES[r.next(3) as usize]));
    }
    Fixture {
        folders,
        space_grants,
        folder_grants,
    }
}

/// The highest role of `roles` (the chain's first).
fn best(a: Option<Role>, b: Option<Role>) -> Option<Role> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, None) => a,
        (None, b) => b,
    }
}

/// The reference resolver: each folder's role top-down, and the navigable
/// folders.
fn reference(f: &Fixture, me: i64, groups: &[i64]) -> (HashMap<i64, Role>, BTreeSet<i64>) {
    let mine =
        |u: Option<i64>, g: Option<i64>| u == Some(me) || g.is_some_and(|g| groups.contains(&g));
    let mut space: HashMap<i64, Role> = HashMap::new();
    for (s, u, g, role) in &f.space_grants {
        if mine(*u, *g) {
            space.insert(*s, best(space.get(s).copied(), Some(*role)).unwrap());
        }
    }
    let mut declared: HashMap<i64, Role> = HashMap::new();
    for (t, u, g, role) in &f.folder_grants {
        if mine(*u, *g) {
            declared.insert(*t, best(declared.get(t).copied(), Some(*role)).unwrap());
        }
    }
    // Parents come before their children (ids grow down the tree).
    let mut roles: HashMap<i64, Role> = HashMap::new();
    for (id, s, parent, restricted) in &f.folders {
        let above = match parent {
            Some(p) => roles.get(p).copied(),
            None => space.get(s).copied(),
        };
        let inherited = match restricted {
            true => above.filter(|r| *r == Role::Manager),
            false => above,
        };
        if let Some(role) = best(inherited, declared.get(id).copied()) {
            roles.insert(*id, role);
        }
    }
    let parents: HashMap<i64, Option<i64>> = f.folders.iter().map(|f| (f.0, f.2)).collect();
    let mut navigable = BTreeSet::new();
    for id in roles.keys() {
        let mut at = parents[id];
        while let Some(p) = at {
            navigable.insert(p);
            at = parents[&p];
        }
    }
    navigable.retain(|id| !roles.contains_key(id));
    (roles, navigable)
}

async fn insert(db: &Db, f: &Fixture) {
    let opt = |v: Option<i64>| v.map_or("NULL".to_owned(), |v| v.to_string());
    let mut sql = String::from("INSERT INTO tp_space (id) VALUES (1), (2);\n");
    for (id, s, p, r) in &f.folders {
        sql += &format!(
            "INSERT INTO tp_folder (id, space_id, parent_id, restricted) VALUES ({id}, {s}, {}, {r});\n",
            opt(*p)
        );
    }
    for (table, grants) in [
        ("tp_space_grant", &f.space_grants),
        ("tp_folder_grant", &f.folder_grants),
    ] {
        for (t, u, g, role) in grants {
            sql += &format!(
                "INSERT INTO {table} (target_id, user_id, group_id, permission) VALUES ({t}, {}, {}, '{}');\n",
                opt(*u),
                opt(*g),
                role.value()
            );
        }
    }
    db.batch_execute(&sql).await.unwrap();
}

/// For three generated deployments, every user and group mix, every
/// folder and role: `granted`, `levels` and `navigable` as the reference.
#[tokio::test]
async fn granted_levels_and_navigable_as_the_reference() {
    let Some(db) = schema("zeste_tp_differential").await else {
        return;
    };
    let users: [(i64, &[i64]); 6] = [
        (1, &[]),
        (2, &[10]),
        (3, &[11, 12]),
        (4, &[10, 12]),
        (5, &[12]),
        (6, &[]),
    ];
    // How many (user, folder, role) the reference grants, and navigable
    // folders: the comparison compares something.
    let (mut granted_pairs, mut navigable_pairs) = (0, 0);
    for seed in [1, 7, 42] {
        db.batch_execute("DELETE FROM tp_folder_grant; DELETE FROM tp_space_grant; DELETE FROM tp_folder; DELETE FROM tp_space;")
            .await
            .unwrap();
        let f = fixture(seed);
        insert(&db, &f).await;
        let ids: Vec<FolderId> = f.folders.iter().map(|f| FolderId::new(f.0)).collect();
        for (me, groups) in users {
            let who = user(me, groups);
            let (roles, navigable) = reference(&f, me, groups);
            let ctx = zeste::api::Ctx::new(db.clone(), Some(who.clone()));
            let levels = Folder::levels(&ctx, &ids).await.unwrap();
            for role in ROLES {
                let expected: BTreeSet<i64> = roles
                    .iter()
                    .filter(|(_, r)| **r <= role)
                    .map(|(id, _)| *id)
                    .collect();
                let got = kept(&db, Folder::granted(&who, role)).await;
                assert_eq!(got, expected, "seed {seed}, user {me}, {role:?}: granted");
                granted_pairs += expected.len();
                let by_levels: BTreeSet<i64> = levels
                    .iter()
                    .filter(|(_, l)| l.contains(role))
                    .map(|(id, _)| id.into_raw())
                    .collect();
                assert_eq!(
                    by_levels, expected,
                    "seed {seed}, user {me}, {role:?}: levels"
                );
            }
            let got = kept(&db, Folder::navigable(&who)).await;
            assert_eq!(got, navigable, "seed {seed}, user {me}: navigable");
            navigable_pairs += navigable.len();
        }
    }
    println!("{granted_pairs} granted, {navigable_pairs} navigable");
    assert!(granted_pairs > 200 && navigable_pairs > 10);
}
