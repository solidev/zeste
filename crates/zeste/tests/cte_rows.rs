//! CTEs whose columns are a `#[derive(Row)]` struct's: `Cte::of` (a row
//! of a model), `Cte::recursive_of` (a row without a model,
//! `#[row(cte)]`), their columns read typed with `c()`, their rows read
//! as the row; read back from PostgreSQL when there is one.

use zeste::prelude::*;
use zeste::query::func;

#[derive(Debug, Clone, Model)]
#[model(table = "cterows_area")]
pub struct Area {
    pub id: i64,
    pub name: String,
    #[fk(Area, name = parent, on_delete = set_null)]
    pub parent_id: Option<i64>,
}

#[derive(Debug, Clone, Model)]
#[model(table = "cterows_shop")]
pub struct Shop {
    pub id: i64,
    pub name: String,
    #[fk(Area)]
    pub area_id: i64,
    pub opened: Option<i32>,
}

/// The areas that have a shop, with the shop's name.
#[derive(Debug, Row)]
#[row(of = Shop)]
pub struct Stocked {
    #[row(from = area_id)]
    pub area: i64,
    #[row(from = name)]
    pub shop: String,
    pub opened: Option<i32>,
    #[row(skip)]
    pub seen: bool,
}

/// The areas below one, with how deep they are.
#[derive(Debug, PartialEq, Row)]
#[row(cte)]
pub struct Below {
    pub id: i64,
    pub name: String,
    pub depth: i64,
}

fn below(root: i64) -> Cte<Below> {
    Cte::recursive_of(
        "below",
        Query::<Area>::new()
            .filter(Area::id().eq(root))
            .select(Below::columns((Area::id(), Area::name(), func::int(0)))),
        |below| {
            Query::<Area>::new()
                .join_cte(below, Area::parent_id().eq(below.c().id()))
                .select(Below::columns((
                    Area::id(),
                    Area::name(),
                    below.c().depth() + 1,
                )))
        },
    )
}

#[test]
fn a_ctes_columns_are_its_rows_fields() {
    let stocked = Cte::of("stocked", Query::<Shop>::new().select(Stocked::columns()));
    let query = Query::<Area>::new()
        .with(&stocked)
        .join_cte(&stocked.r(), Area::id().eq(stocked.c().area()))
        .select((Area::name(), stocked.c().shop(), stocked.c().opened()));
    let sql = query.to_sql().unwrap().to_string();
    assert!(
        sql.starts_with("WITH \"stocked\"(\"area\", \"shop\", \"opened\") AS (SELECT"),
        "{sql}"
    );
    assert!(sql.contains("\"stocked\".\"shop\""), "{sql}");
    // `seen` is not read: not a column of the CTE.
    assert!(!sql.contains("seen"), "{sql}");
    // The rows of the query are typed by the row's fields: `Option` for
    // a field that may be null.
    let _: Query<Area, (String, String, Option<i32>)> = query;
}

#[test]
fn a_recursive_cte_of_a_row_without_a_model() {
    let sql = below(1).rows().to_sql().unwrap().to_string();
    assert!(
        sql.starts_with("WITH RECURSIVE \"below\"(\"id\", \"name\", \"depth\") AS (SELECT"),
        "{sql}"
    );
    assert!(sql.contains("(\"below\".\"depth\" + $3)"), "{sql}");
}

#[tokio::test]
async fn read_back() {
    let Some(url) = zeste::db::testing::database_url() else {
        return;
    };
    let db = Db::connect_fresh_schema(&url, "zeste_cterows")
        .await
        .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Area>(),
        zeste::schema::Table::of::<Shop>(),
    ]))
    .await
    .unwrap();
    db.batch_execute(
        "INSERT INTO cterows_area (id, name, parent_id)
             VALUES (1, 'Nord', NULL), (2, 'Lille', 1), (3, 'Wazemmes', 2), (4, 'Sud', NULL);
         INSERT INTO cterows_shop (id, name, area_id, opened)
             VALUES (10, 'Bakery', 2, 1990), (11, 'Market', 3, NULL);",
    )
    .await
    .unwrap();

    // A CTE of a row of a model, joined, its columns read typed.
    let stocked = Cte::of("stocked", Query::<Shop>::new().select(Stocked::columns()));
    let query = Query::<Area>::new()
        .with(&stocked)
        .join_cte(&stocked.r(), Area::id().eq(stocked.c().area()))
        .select((Area::name(), stocked.c().shop(), stocked.c().opened()))
        .order_by([Area::id().asc()]);
    assert_eq!(
        db.rows(&query).await.unwrap(),
        [
            ("Lille".to_owned(), "Bakery".to_owned(), Some(1990)),
            ("Wazemmes".to_owned(), "Market".to_owned(), None)
        ]
    );

    // Its rows, read as the row.
    let rows = db.rows(&stocked.rows()).await.unwrap();
    let mut shops: Vec<(&str, bool)> = rows.iter().map(|r| (r.shop.as_str(), r.seen)).collect();
    shops.sort();
    assert_eq!(shops, [("Bakery", false), ("Market", false)]);

    // One of its columns, for `in_sub`.
    let query = Query::<Area>::new()
        .with(&stocked)
        .filter(Area::id().in_sub(stocked.values(|c| c.area())))
        .select(Area::name())
        .order_by([Area::id().asc()]);
    assert_eq!(
        db.rows(&query).await.unwrap(),
        [("Lille".to_owned(),), ("Wazemmes".to_owned(),)]
    );

    // A recursive CTE: its rows, as the row.
    let mut rows = db.rows(&below(1).rows()).await.unwrap();
    rows.sort_by_key(|r| r.id);
    assert_eq!(
        rows,
        [
            Below {
                id: 1,
                name: "Nord".into(),
                depth: 0
            },
            Below {
                id: 2,
                name: "Lille".into(),
                depth: 1
            },
            Below {
                id: 3,
                name: "Wazemmes".into(),
                depth: 2
            },
        ]
    );

    // Joined, and read twice under two names: each area with the areas
    // as deep as it below the root.
    let below = below(1);
    let other = below.r().alias("other");
    let query = Query::<Shop>::new()
        .with(&below)
        .join_cte(&below.r(), Shop::area_id().eq(below.c().id()))
        .join_cte(&other, other.c().depth().eq(below.c().depth()))
        .select((Shop::name(), below.c().depth(), other.c().name()))
        .order_by([Shop::id().asc()]);
    assert_eq!(
        db.rows(&query).await.unwrap(),
        [
            ("Bakery".to_owned(), 1, "Lille".to_owned()),
            ("Market".to_owned(), 2, "Wazemmes".to_owned())
        ]
    );
}
