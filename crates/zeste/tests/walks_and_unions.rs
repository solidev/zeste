//! Tree walks and unions, typed: a walk's CTE is a `Cte<Descent<M>>` or a
//! `Cte<Ascent<M>>` whose columns are read with `c()`, its keys the
//! model's (`ZoneId`); `with_start()` is read as `(ZoneId, ZoneId)` pairs;
//! a union of selected columns is a `Union<Out>`, read as `Out`. Read back
//! from PostgreSQL when there is one.

use zeste::prelude::*;
use zeste::query::func;
use zeste::query::tree::{Ascent, Descent};

#[derive(Debug, Clone, Model)]
#[model(table = "walks_zone", tree = "parent_id")]
pub struct Zone {
    pub id: ZoneId,
    pub name: String,
    #[fk(Zone, on_delete = set_null)]
    pub parent_id: Option<ZoneId>,
}

#[derive(Debug, Clone, Model)]
#[model(table = "walks_kiosk")]
pub struct Kiosk {
    pub id: KioskId,
    pub name: String,
    #[fk(Zone)]
    pub zone_id: ZoneId,
}

/// A name and where it comes from: a row without a model, which names a
/// union's columns.
#[derive(Debug, PartialEq, Row)]
#[row(cte)]
pub struct Named {
    pub name: String,
    pub rank: i64,
}

#[test]
fn a_walks_columns_are_typed() {
    let below = Zone::descendants(1);
    let _: &Cte<Descent<Zone>> = &below;
    let query = Query::<Kiosk>::new()
        .with(&below)
        .join_cte(&below.r(), Kiosk::zone_id().eq(below.c().key()))
        .select((Kiosk::name(), below.c().start(), below.c().depth()));
    let _: Query<Kiosk, (String, ZoneId, i64)> = query.clone();
    let sql = query.to_sql().unwrap().to_string();
    assert!(
        sql.starts_with(
            "WITH RECURSIVE \"zone_tree\"(\"start\", \"key\", \"depth\", \"level\", \"seen\") AS"
        ),
        "{sql}"
    );
    assert!(sql.contains("(\"zone_tree\".\"depth\" + 1)"), "{sql}");

    let up: Cte<Ascent<Zone>> = Zone::ancestors_of([ZoneId::new(3)]);
    let query = Query::<Zone>::new()
        .with(&up)
        .join_cte(&up.r(), Zone::id().eq(up.c().key()))
        .select((up.c().start(), up.c().parent(), up.c().height()));
    let _: Query<Zone, (ZoneId, Option<ZoneId>, i64)> = query;
    // The rows read leave `seen` out.
    let rows = up.rows().to_sql().unwrap().to_string();
    assert!(!rows.contains("\"zone_up\".\"seen\" FROM"), "{rows}");
}

#[test]
fn a_union_of_selected_columns() {
    let names = Query::<Zone>::new()
        .select(Zone::name())
        .union(Query::<Kiosk>::new().select(Kiosk::name()));
    let _: Union<(String,)> = names.clone();
    assert_eq!(
        names.to_sql().unwrap().to_string(),
        "SELECT *\nFROM ((SELECT \"t0\".\"name\" FROM \"walks_zone\" AS \"t0\") UNION \
         (SELECT \"t0\".\"name\" FROM \"walks_kiosk\" AS \"t0\")) AS \"united\""
    );
    let named = Query::<Zone>::new()
        .select(Named::columns((Zone::name(), func::int(0))))
        .union_all(Query::<Kiosk>::new().select(Named::columns((Kiosk::name(), func::int(1)))));
    let named = named
        .clone()
        .order_by([named.c().rank().asc(), named.c().name().asc()]);
    let sql = named.to_sql().unwrap().to_string();
    assert!(
        sql.contains(" UNION ALL ") && sql.contains("AS \"united\"(\"name\", \"rank\")"),
        "{sql}"
    );
    assert!(
        sql.contains("ORDER BY \"united\".\"rank\", \"united\".\"name\""),
        "{sql}"
    );
}

#[tokio::test]
async fn read_back() {
    let Some(url) = zeste::db::testing::database_url() else {
        return;
    };
    let db = Db::connect_fresh_schema(&url, "zeste_walks").await.unwrap();
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Zone>(),
        zeste::schema::Table::of::<Kiosk>(),
    ]))
    .await
    .unwrap();
    db.batch_execute(
        "INSERT INTO walks_zone (id, name, parent_id)
             VALUES (1, 'Nord', NULL), (2, 'Lille', 1), (3, 'Wazemmes', 2), (4, 'Sud', NULL);
         INSERT INTO walks_kiosk (id, name, zone_id)
             VALUES (10, 'Gare', 2), (11, 'Marché', 3), (12, 'Port', 4);",
    )
    .await
    .unwrap();
    let z = ZoneId::new;

    // A walk down, joined: the kiosks below Nord, with how deep.
    let below = Zone::descendants(1);
    let query = Query::<Kiosk>::new()
        .with(&below)
        .join_cte(&below.r(), Kiosk::zone_id().eq(below.c().key()))
        .select((Kiosk::name(), below.c().depth()))
        .order_by([Kiosk::id().asc()]);
    assert_eq!(
        db.rows(&query).await.unwrap(),
        [("Gare".to_owned(), 1), ("Marché".to_owned(), 2)]
    );
    // Its own rows, as `Descent`s.
    let mut rows = db.rows(&below.rows()).await.unwrap();
    rows.sort_by_key(|d| d.key);
    assert_eq!(
        rows,
        [
            Descent {
                start: z(1),
                key: z(1),
                depth: 0,
                level: None
            },
            Descent {
                start: z(1),
                key: z(2),
                depth: 1,
                level: None
            },
            Descent {
                start: z(1),
                key: z(3),
                depth: 2,
                level: None
            },
        ]
    );
    // With a level option, the level is known.
    let (before, walk) = Zone::subtree(1).at_level(2).ctes("deep");
    let mut query = Query::<Zone>::new();
    for cte in &before {
        query = query.with(cte);
    }
    let query = query
        .with(&walk)
        .join_cte(&walk.r(), Zone::id().eq(walk.c().key()))
        .select((Zone::name(), walk.c().level()))
        .order_by([Zone::id().asc()]);
    assert_eq!(
        db.rows(&query).await.unwrap(),
        [
            ("Nord".to_owned(), Some(0)),
            ("Lille".to_owned(), Some(1)),
            ("Wazemmes".to_owned(), Some(2))
        ]
    );

    // A walk up, as `Ascent`s.
    let up = Zone::ancestors_of([z(3)]);
    let mut rows = db.rows(&up.rows()).await.unwrap();
    rows.sort_by_key(|a| a.height);
    assert_eq!(
        rows,
        [
            Ascent {
                start: z(3),
                key: z(3),
                parent: Some(z(2)),
                height: 0
            },
            Ascent {
                start: z(3),
                key: z(2),
                parent: Some(z(1)),
                height: 1
            },
            Ascent {
                start: z(3),
                key: z(1),
                parent: None,
                height: 2
            },
        ]
    );

    // `(start, key)` pairs, nothing written.
    let mut pairs = db
        .rows(&Zone::ancestry(vec![3, 4]).with_start())
        .await
        .unwrap();
    pairs.sort();
    assert_eq!(
        pairs,
        [(z(3), z(1)), (z(3), z(2)), (z(3), z(3)), (z(4), z(4))]
    );
    let mut pairs = db
        .rows(&Zone::subtree(z(1)).without_self().with_start())
        .await
        .unwrap();
    pairs.sort();
    assert_eq!(pairs, [(z(1), z(2)), (z(1), z(3))]);

    // The tree, typed: its keys and paths are the model's.
    let tree = Zone::tree_by_text(Zone::name().expr());
    let query = Query::<Zone>::new()
        .with_tree(&tree)
        .select((tree.key(), tree.path()))
        .order_by([tree.asc()]);
    assert_eq!(
        db.rows(&query).await.unwrap(),
        [
            (z(1), vec![z(1)]),
            (z(2), vec![z(1), z(2)]),
            (z(3), vec![z(1), z(2), z(3)]),
            (z(4), vec![z(4)]),
        ]
    );

    // Paths, typed by the model.
    let paths = Zone::paths(&db, [z(3)], Zone::name()).await.unwrap();
    assert_eq!(
        paths[&z(3)],
        [
            (z(1), "Nord".to_owned()),
            (z(2), "Lille".to_owned()),
            (z(3), "Wazemmes".to_owned())
        ]
    );

    // A union of two models' names, read as the tuple.
    let names = Query::<Zone>::new()
        .filter(Zone::parent_id().is_null())
        .select(Zone::name())
        .union(Query::<Kiosk>::new().select(Kiosk::name()));
    let mut rows = db.rows(&names).await.unwrap();
    rows.sort();
    assert_eq!(
        rows,
        [
            ("Gare".to_owned(),),
            ("Marché".to_owned(),),
            ("Nord".to_owned(),),
            ("Port".to_owned(),),
            ("Sud".to_owned(),)
        ]
    );

    // A union of a row's columns, ordered and limited by them.
    let named = Query::<Zone>::new()
        .select(Named::columns((Zone::name(), func::int(0))))
        .union_all(Query::<Kiosk>::new().select(Named::columns((Kiosk::name(), func::int(1)))));
    let named = named
        .clone()
        .filter(named.c().name().ne("Sud"))
        .order_by([named.c().rank().desc(), named.c().name().asc()])
        .limit(4);
    assert_eq!(
        db.rows(&named).await.unwrap(),
        [
            Named {
                name: "Gare".to_owned(),
                rank: 1
            },
            Named {
                name: "Marché".to_owned(),
                rank: 1
            },
            Named {
                name: "Port".to_owned(),
                rank: 1
            },
            Named {
                name: "Lille".to_owned(),
                rank: 0
            },
        ]
    );
    // Its columns in a sub-query: the zones also named as a kiosk is.
    let both = Query::<Zone>::new()
        .select(Zone::name())
        .union_all(Query::<Kiosk>::new().select(Kiosk::name()));
    let query = Query::<Zone>::new()
        .filter(Zone::name().in_sub(both))
        .select(Zone::id());
    assert_eq!(db.rows(&query).await.unwrap().len(), 4);

    // A union of the model's rows is still a query of the model.
    let zones = Query::<Zone>::new()
        .filter(Zone::id().eq(z(1)))
        .union(Query::<Zone>::new().filter(Zone::id().eq(z(4))))
        .order_by([Zone::id().asc()]);
    let names: Vec<String> = db
        .all(&zones)
        .await
        .unwrap()
        .into_iter()
        .map(|z| z.name)
        .collect();
    assert_eq!(names, ["Nord", "Sud"]);
}
