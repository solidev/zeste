//! Columns of PostgreSQL enumerated types (`#[derive(EnumType)]`), on
//! PostgreSQL: the DDL, written and read back by every kind of write,
//! filtered and ordered in the type's order, refused when the database
//! does not know a label.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set.

use zeste::prelude::*;

/// The state of a record, whose values and labels differ.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, EnumType)]
pub enum RecordStatus {
    #[default]
    #[choice("OK", "Actif")]
    Ok,
    #[choice("KO", "Inactif")]
    Ko,
}

/// A unit, named by the attribute; values in snake case from the names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, EnumType)]
#[enum_type(name = "test_unit")]
pub enum Unit {
    #[default]
    Piece,
    Kg,
    LitreBottle,
}

#[derive(Debug, Clone, PartialEq, Model)]
#[model(table = "enum_item")]
pub struct Item {
    pub id: i64,
    pub status: RecordStatus,
    pub unit: Option<Unit>,
    pub units: Vec<Unit>,
}

async fn schema(name: &str) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    let db = Db::connect_fresh_schema(&url, name)
        .await
        .expect("a schema");
    db.batch_execute(
        "CREATE TYPE record_status AS ENUM ('OK', 'KO'); \
         CREATE TYPE test_unit AS ENUM ('piece', 'kg', 'litre_bottle');",
    )
    .await
    .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Item>()]))
        .await
        .unwrap();
    Some(db)
}

fn item(id: i64, status: RecordStatus, unit: Option<Unit>, units: Vec<Unit>) -> Item {
    Item {
        id,
        status,
        unit,
        units,
    }
}

#[test]
fn the_column_is_of_the_type() {
    let ddl = zeste::schema::ddl(&[zeste::schema::Table::of::<Item>()]);
    assert!(ddl.contains("\"status\" record_status NOT NULL"), "{ddl}");
    assert!(ddl.contains("\"unit\" test_unit,"), "{ddl}");
    assert!(ddl.contains("\"units\" test_unit[] NOT NULL"), "{ddl}");
    let table = zeste::schema::Table::of::<Item>();
    let status = table.columns.iter().find(|c| c.name == "status").unwrap();
    assert_eq!(status.enum_type, Some("record_status"));
    let units = table.columns.iter().find(|c| c.name == "units").unwrap();
    assert_eq!(units.enum_type, Some("test_unit"));
    assert_eq!(<Unit as EnumType>::NAME, "test_unit");
    assert_eq!(Unit::LitreBottle.value(), "litre_bottle");
    assert_eq!(Unit::LitreBottle.label(), "Litre bottle");
    assert_eq!(RecordStatus::Ko.label(), "Inactif");
}

#[tokio::test]
async fn written_read_filtered_and_ordered() {
    let Some(db) = schema("zeste_enum_types").await else {
        return;
    };
    // An insert, an object's insert, a bulk create (arrays as text).
    db.insert(
        &Insert::<Item>::new()
            .value(Item::status(), RecordStatus::Ko)
            .value(Item::unit(), Unit::Kg)
            .value(Item::units(), vec![Unit::Kg, Unit::Piece]),
    )
    .await
    .unwrap();
    item(2, RecordStatus::Ok, None, vec![])
        .insert(&db)
        .await
        .unwrap();
    let bulk = [
        item(
            3,
            RecordStatus::Ok,
            Some(Unit::LitreBottle),
            vec![Unit::LitreBottle],
        ),
        item(
            4,
            RecordStatus::Ko,
            Some(Unit::Piece),
            vec![Unit::Piece, Unit::Kg],
        ),
    ];
    db.bulk_create(&bulk).await.unwrap();

    // Read back.
    let by_id = Query::<Item>::new().order_by([Item::id().asc()]);
    let rows = db.all(&by_id).await.unwrap();
    assert_eq!(
        rows[0],
        item(
            1,
            RecordStatus::Ko,
            Some(Unit::Kg),
            vec![Unit::Kg, Unit::Piece]
        )
    );
    assert_eq!(rows[1], item(2, RecordStatus::Ok, None, vec![]));
    assert_eq!(rows[2].units, [Unit::LitreBottle]);

    // Filtered: equal, in a list, greater in the type's order, arrays.
    let ko = Query::<Item>::new().filter(Item::status().eq(RecordStatus::Ko));
    assert_eq!(db.count(&ko).await.unwrap(), 2);
    let some = Query::<Item>::new().filter(Item::unit().in_([Unit::Kg, Unit::Piece]));
    assert_eq!(db.count(&some).await.unwrap(), 2);
    let after_piece = Query::<Item>::new().filter(Item::unit().gt(Unit::Piece));
    assert_eq!(db.count(&after_piece).await.unwrap(), 2);
    let with_kg = Query::<Item>::new().filter(Item::units().overlaps([Unit::Kg]));
    assert_eq!(db.count(&with_kg).await.unwrap(), 2);
    let both = Query::<Item>::new().filter(Item::units().contains([Unit::Kg, Unit::Piece]));
    assert_eq!(db.count(&both).await.unwrap(), 2);

    // Ordered in the type's order (`OK` before `KO`), not alphabetically.
    let by_status = Query::<Item>::new().order_by([Item::status().asc(), Item::id().asc()]);
    let ids: Vec<i64> = db
        .all(&by_status)
        .await
        .unwrap()
        .iter()
        .map(|i| i.id)
        .collect();
    assert_eq!(ids, [2, 3, 1, 4]);

    // An update, an object's save, a bulk update.
    let set = Update::<Item>::new()
        .set(Item::status(), RecordStatus::Ok)
        .filter(Item::id().eq(1));
    assert_eq!(db.execute(&set).await.unwrap(), 1);
    let mut two = rows[1].clone();
    two.units = vec![Unit::Piece];
    two.save(&db).await.unwrap();
    let mut changed = db.all(&by_id).await.unwrap();
    for row in &mut changed {
        row.unit = Some(Unit::LitreBottle);
    }
    db.bulk_update(&changed, &[ItemColumn::Unit]).await.unwrap();
    let rows = db.all(&by_id).await.unwrap();
    assert_eq!(rows[0].status, RecordStatus::Ok);
    assert_eq!(rows[1].units, [Unit::Piece]);
    assert!(rows.iter().all(|r| r.unit == Some(Unit::LitreBottle)));
}

#[tokio::test]
async fn a_label_the_database_lacks_is_its_error() {
    let Some(db) = schema("zeste_enum_types_missing").await else {
        return;
    };
    db.batch_execute(
        "DROP TABLE enum_item; DROP TYPE test_unit; \
                      CREATE TYPE test_unit AS ENUM ('piece', 'kg');",
    )
    .await
    .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Item>()]))
        .await
        .unwrap();
    let write = item(1, RecordStatus::Ok, Some(Unit::LitreBottle), vec![])
        .insert(&db)
        .await;
    let error = write.expect_err("refused").to_string();
    assert!(error.contains("litre_bottle"), "{error}");
}

#[tokio::test]
async fn dbcheck_compares_the_labels() {
    let Some(db) = schema("zeste_enum_types_check").await else {
        return;
    };
    let tables = [zeste::schema::Table::of::<Item>()];
    assert_eq!(db.check_schema(&tables).await.unwrap(), []);
    // A label the database lacks, one the model lacks.
    db.batch_execute(
        "ALTER TYPE record_status RENAME VALUE 'KO' TO 'ARC'; \
         ALTER TYPE test_unit ADD VALUE 'litre' BEFORE 'piece';",
    )
    .await
    .unwrap();
    let said: Vec<String> = db
        .check_schema(&tables)
        .await
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        said,
        [
            "the enumerated type record_status: KO not in the database (writing them fails: \
             migrate); ARC not in the model (rows holding them cannot be read: add the variants)",
            "the enumerated type test_unit: litre not in the model (rows holding them cannot be \
             read: add the variants)",
        ]
    );
}
