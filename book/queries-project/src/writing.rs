//! queries/writing.md

use accounts_models::USER_GROUPS;
use fleet_models::{Train, TrainId};
use network_models::{Region, Station};
use zeste::db::Db;
use zeste::db::jiff::civil::Date;
use zeste::prelude::*;
use zeste::query::func;

use crate::show;

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // What the database refuses changes nothing: outside the transaction.
    // ANCHOR: restrict
    let refused = db
        .delete(&Delete::<Train>::new().filter(Train::id().eq(1)))
        .await;
    // ANCHOR_END: restrict
    show::refused(
        "writing-restrict",
        refused.err().map(|e| e.to_string()).unwrap_or_default(),
    );
    // ANCHOR: unique
    let taken = db
        .insert(
            &Insert::<Train>::new()
                .value(Train::number(), "FRET42")
                .value(Train::name(), "Again")
                .value(Train::kind(), "passenger")
                .value(Train::depot_id(), 1),
        )
        .await;
    if let Err(e) = &taken {
        if let Some((zeste::db::Constraint::Unique, name)) = e.constraint() {
            println!("{name} is taken");
        }
    }
    // ANCHOR_END: unique
    let e = taken.err().expect("a number already taken");
    show::refused("writing-unique", format!("{e}\n{:?}", e.constraint()));

    let tx = db.begin().await?;
    let db = tx.db();
    // ANCHOR: insert
    let insert = Insert::<Train>::new()
        .value(Train::number(), "TGV1")
        .value(Train::name(), "Le Mistral")
        .value(Train::kind(), "passenger")
        .value(Train::depot_id(), 1);
    let train: Train = db.insert(&insert).await?;
    // ANCHOR_END: insert
    show::sql("writing-insert", insert.to_sql());
    show::value("writing-insert", &train);

    // ANCHOR: insert-keyed
    let insert = Insert::<Train>::new()
        .value(Train::number(), "TGV2")
        .value(Train::name(), "Le Capitole")
        .value(Train::kind(), "passenger")
        .value(Train::depot_id(), 1);
    let (key, _train): (TrainId, Train) = db.insert_keyed(&insert).await?;
    // ANCHOR_END: insert-keyed
    show::value("writing-insert-keyed", key);

    // ANCHOR: insert-expression
    let computed = Insert::<Train>::new()
        .value(Train::number(), "TGV3")
        .value(Train::name(), func::text("Le Train Bleu"))
        .value(Train::kind(), "passenger")
        .value(Train::depot_id(), 1);
    // ANCHOR_END: insert-expression
    show::refused(
        "writing-insert-expression",
        computed
            .to_sql()
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default(),
    );

    // ANCHOR: update
    let retire = Update::<Train>::new()
        .set(Train::status(), "retired")
        .filter(Train::id().eq(train.id));
    let changed: u64 = db.execute(&retire).await?;
    // ANCHOR_END: update
    show::sql("writing-update", retire.to_sql());
    show::value("writing-update", changed);

    // ANCHOR: set-null
    let unopened = Update::<Station>::new()
        .set(Station::opened(), None::<Date>)
        .filter(Station::id().eq(6));
    // ANCHOR_END: set-null
    show::sql("writing-set-null", unopened.to_sql());

    // ANCHOR: computed
    let more = Update::<Station>::new()
        .set(Station::platforms(), Station::platforms() + 1)
        .filter(Station::city().eq("Paris"));
    db.execute(&more).await?;
    // ANCHOR_END: computed
    show::sql("writing-computed", more.to_sql());

    // ANCHOR: case
    // Django: update(platforms=Case(When(platforms__lt=8, then=Value(8)), default=F("platforms")))
    let at_least = Update::<Station>::new()
        .set(
            Station::platforms(),
            func::case()
                .when(Station::platforms().lt(8), 8)
                .default(Station::platforms()),
        )
        .filter(Station::region().name().eq("Finistère"));
    db.execute(&at_least).await?;
    // ANCHOR_END: case
    show::sql("writing-case", at_least.to_sql());

    // ANCHOR: through
    let breton = Update::<Station>::new()
        .set(Station::status(), "open")
        .filter(Station::region().name().eq("Finistère"));
    let changed = db.execute(&breton).await?;
    // ANCHOR_END: through
    show::sql("writing-through", breton.to_sql());
    show::value("writing-through", changed);
    // ANCHOR: delete-through
    let gone = Delete::<Region>::new().filter(Region::parent().name().eq("Nowhere"));
    // ANCHOR_END: delete-through
    show::sql("writing-delete-through", gone.to_sql());

    // ANCHOR: no-filter
    let everything = Update::<Train>::new().set(Train::status(), "active");
    // ANCHOR_END: no-filter
    show::refused(
        "writing-no-filter",
        db.execute(&everything)
            .await
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default(),
    );
    // ANCHOR: every-row
    let every_train = Update::<Train>::new()
        .set(Train::status(), "active")
        .filter(Cond::Const(true));
    // ANCHOR_END: every-row
    show::sql("writing-every-row", every_train.to_sql());

    // ANCHOR: delete
    let delete = Delete::<Train>::new().filter(Train::number().in_(["TGV1", "TGV2"]));
    let gone: u64 = db.delete(&delete).await?;
    // ANCHOR_END: delete
    show::sql("writing-delete", delete.to_sql());
    show::value("writing-delete", gone);

    // ANCHOR: link
    let added = db.link(&USER_GROUPS, 5, 1).await?; // true: the link was added
    let again = db.link(&USER_GROUPS, 5, 1).await?; // false: it was there already
    let removed = db.unlink(&USER_GROUPS, 5, 1).await?; // true: it was removed
    let none = db.unlink(&USER_GROUPS, 5, 1).await?; // false: there was none
    // ANCHOR_END: link
    show::value("writing-link", (added, again, removed, none));

    tx.rollback().await?;
    Ok(())
}
