//! The chapter on models: the DDL of the lab's models, and what a column
//! of choices does with the values a table held before.

use zeste::db::Db;
use zeste::prelude::*;
use zeste::schema::Table;

use crate::lab::*;
use crate::show;

fn ddl(name: &str, table: Table) {
    show::text(name, &zeste::db::schema::ddl(&[table]));
}

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    ddl("ddl-everything", Table::of::<Everything>());
    ddl("ddl-order", Table::of::<Order>());
    ddl("ddl-alarm", Table::of::<Alarm>());
    ddl("ddl-tag", Table::of::<Tag>());
    ddl("ddl-k3", Table::of::<K3>());
    ddl("ddl-country", Table::of::<Country>());
    ddl("ddl-k2", Table::of::<K2>());
    ddl("ddl-country-named", Table::of::<CountryNamed>());
    ddl("ddl-keyed", Table::of::<Keyed>());
    ddl("ddl-profile", Table::of::<Profile>());
    ddl("ddl-article", Table::of::<Article>());
    ddl("ddl-options", Table::of::<Options>());
    ddl("ddl-post", Table::of::<Post>());

    // The orders: created, and given a value from before the choices.
    db.batch_execute(&zeste::db::schema::ddl(&[
        Table::of::<Order>(),
        Table::of::<Alarm>(),
        Table::of::<Tag>(),
    ]))
    .await?;
    db.batch_execute(
        "INSERT INTO lab_order (status) VALUES ('draft'), ('paid'), ('archived'), ('archived');
         INSERT INTO lab_tag (name) VALUES ('rust');",
    )
    .await?;

    // ANCHOR: choices
    let paid = OrderStatus::PaidInFull;
    let said = (paid.value(), paid.label(), OrderStatus::CHOICES);
    // ANCHOR_END: choices
    show::value("choices-said", said);
    show::text(
        "choices-json",
        &format!("{}\n", serde_json_value(&OrderStatus::PaidInFull)),
    );

    // ANCHOR: compare
    let unpaid = Query::<Order>::new().filter(Order::status().ne(OrderStatus::PaidInFull));
    // ANCHOR_END: compare
    show::cond("choices-compare", unpaid.to_sql());

    // ANCHOR: strict-read
    let read = db.all(&Query::<Order>::new()).await;
    // ANCHOR_END: strict-read
    show::refused(
        "choices-strict-read",
        read.err().map(|e| e.to_string()).unwrap_or_default(),
    );

    // ANCHOR: kept-read
    let orders = db
        .all(&Query::<KeptOrder>::new().order_by([KeptOrder::id().asc()]))
        .await?;
    for order in &orders {
        match &order.status {
            KeptStatus::Other(before) => println!("order {}: {before}, from before", order.id),
            status => println!("order {}: {}", order.id, status.label()),
        }
    }
    // ANCHOR_END: kept-read
    show::rows(
        "choices-kept-read",
        orders.iter().map(|o| (o.id, o.status.clone())),
    );
    // ANCHOR: kept-filter
    let archived = Query::<KeptOrder>::new()
        .filter(KeptOrder::status().eq(KeptStatus::Other("archived".into())));
    // ANCHOR_END: kept-filter
    show::value("choices-kept-filter", db.count(&archived).await?);

    // What dbcheck says of the table, with each type.
    let strict = db.check_choices(&[Table::of::<Order>()]).await?;
    let kept = db.check_choices(&[Table::of::<KeptOrder>()]).await?;
    show::text("choices-dbcheck", &format!("{}\n{}\n", strict[0], kept[0]));

    // ANCHOR: level-use
    let alarm: Alarm = db
        .insert(&Insert::<Alarm>::new().value(Alarm::level(), Level::High))
        .await?;
    let high = db
        .count(&Query::<Alarm>::new().filter(Alarm::level().eq(Level::High)))
        .await?;
    // ANCHOR_END: level-use
    show::value("level-use", (alarm, high));

    db.batch_execute(&zeste::db::schema::ddl(&[Table::of::<Article>()]))
        .await?;
    // ANCHOR: check
    let refused = db
        .insert(
            &Insert::<Article>::new()
                .value(Article::title(), "Draft")
                .value(Article::published(), false)
                .value(Article::words(), Vec::<String>::new())
                .value(Article::version(), 0)
                .value(Article::author_id(), 1),
        )
        .await;
    // ANCHOR_END: check
    show::refused(
        "constraints-check",
        refused.err().map(|e| e.to_string()).unwrap_or_default(),
    );

    // ANCHOR: missing
    let databases = zeste::api::Databases::new(db.clone());
    let problems = databases.missing(&[Table::of::<Tag>(), Table::of::<Visit>()]);
    // ANCHOR_END: missing
    show::text("databases-missing", &format!("{}\n", problems.join("\n")));

    // ANCHOR: tag-insert
    let tag = Tag {
        id: TagId::new(0),
        name: "trains".into(),
    }
    .insert(db)
    .await?;
    // ANCHOR_END: tag-insert
    show::value("tag-insert", tag);
    Ok(())
}

fn serde_json_value<T: serde::Serialize>(value: &T) -> String {
    zeste::api::serde_json::to_string(value).unwrap()
}
