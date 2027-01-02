//! Fixtures whose rows need others to be there: a check that wants a key
//! finds it, whatever the order of the rows in the file, be it a key to
//! the same table or to one that points back; only a loop has a key set
//! once every row is in.

use serde_json::{Value, json};
use zeste::db::Db;
use zeste::db::fixtures::load;
use zeste::prelude::*;
use zeste::schema::Table;

/// A bill, or what gives one back: a credit note names its bill.
#[derive(Debug, Clone, Model)]
#[model(table = "fxo_bill")]
#[check(name = "fxo_bill_credit", sql = "(net < 0) = (credits_id IS NOT NULL)")]
pub struct Bill {
    pub id: i64,
    pub net: i64,
    #[fk(Bill, reverse = credit_notes)]
    pub credits_id: Option<i64>,
}

/// A page shows a text or a picture, never nothing.
#[derive(Debug, Clone, Model)]
#[model(table = "fxo_page")]
#[check(
    name = "fxo_page_shows",
    sql = "title IS NOT NULL OR picture_id IS NOT NULL"
)]
pub struct Page {
    pub id: i64,
    pub title: Option<String>,
    #[fk(Picture, reverse = shown_on)]
    pub picture_id: Option<i64>,
}

/// A picture comes from a file or from a page: the two tables name each
/// other.
#[derive(Debug, Clone, Model)]
#[model(table = "fxo_picture")]
#[check(
    name = "fxo_picture_from",
    sql = "file IS NOT NULL OR page_id IS NOT NULL"
)]
pub struct Picture {
    pub id: i64,
    pub file: Option<String>,
    #[fk(Page, reverse = pictures)]
    pub page_id: Option<i64>,
    #[fk(Page, reverse = covers)]
    pub cover_id: Option<i64>,
}

fn tables() -> [Table; 3] {
    [
        Table::of::<Bill>(),
        Table::of::<Page>(),
        Table::of::<Picture>(),
    ]
}

async fn database(schema: &str) -> Option<Db> {
    let db = zeste::testing::empty_schema(schema).await?;
    db.batch_execute(&zeste::schema::ddl(&tables()))
        .await
        .unwrap();
    Some(db)
}

fn bill(id: i64, net: i64, credits: Option<i64>) -> Value {
    json!({ "model": "fxo_bill", "pk": id, "fields": { "net": net, "credits": credits } })
}

fn page(id: i64, title: Option<&str>, picture: Option<i64>) -> Value {
    json!({ "model": "fxo_page", "pk": id, "fields": { "title": title, "picture": picture } })
}

fn picture(id: i64, file: Option<&str>, page: Option<i64>, cover: Option<i64>) -> Value {
    json!({ "model": "fxo_picture", "pk": id,
            "fields": { "file": file, "page": page, "cover": cover } })
}

#[tokio::test]
async fn a_credit_note_before_its_bill() {
    let Some(db) = database("fxo_bills").await else {
        return;
    };
    let rows = [
        bill(1, -10, Some(3)),
        bill(2, 5, None),
        bill(3, 10, None),
        // A note of a bill of the database, once loaded.
        bill(4, -5, Some(2)),
    ];
    let loaded = load(&db, &tables(), &rows).await.unwrap();
    assert_eq!(loaded.tables, [("fxo_bill", 4)]);
    load(&db, &tables(), &rows[3..]).await.unwrap();
    let credits: Vec<(i64, Option<i64>)> = db
        .query_sql("SELECT id, credits_id FROM fxo_bill ORDER BY id", &[])
        .await
        .unwrap();
    assert_eq!(credits, [(1, Some(3)), (2, None), (3, None), (4, Some(2))]);
}

#[tokio::test]
async fn two_tables_that_name_each_other() {
    let Some(db) = database("fxo_pages").await else {
        return;
    };
    // 1 shows 1, drawn from 2, which shows 2, which has a file: no order
    // of the tables does, one of the rows does.
    let rows = [
        page(1, None, Some(1)),
        page(2, None, Some(2)),
        picture(1, None, Some(2), None),
        picture(2, Some("b.png"), None, None),
    ];
    load(&db, &tables(), &rows).await.unwrap();
    load(&db, &tables(), &rows).await.unwrap();
    let chain: Vec<(i64, i64, i64)> = db
        .query_sql(
            "SELECT p.id, i.page_id, q.picture_id FROM fxo_page p \
             JOIN fxo_picture i ON i.id = p.picture_id JOIN fxo_page q ON q.id = i.page_id",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(chain, [(1, 2, 2)]);
}

#[tokio::test]
async fn a_loop_is_closed_at_the_end() {
    let Some(db) = database("fxo_loop").await else {
        return;
    };
    // Each names the other, the picture twice.
    let rows = [
        page(1, Some("Home"), Some(1)),
        picture(1, Some("a.png"), Some(1), Some(1)),
        page(2, None, Some(1)),
    ];
    load(&db, &tables(), &rows).await.unwrap();
    let both: Vec<(i64, i64, i64)> = db
        .query_sql(
            "SELECT p.picture_id, i.page_id, i.cover_id FROM fxo_page p, fxo_picture i \
             WHERE p.id = 1",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(both, [(1, 1, 1)]);
}
