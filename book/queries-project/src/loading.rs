//! queries/loading.md

use std::collections::{BTreeMap, HashMap};

use accounts_models::{Group, GroupId, USER_GROUPS, UserId};
use fleet_models::{Train, TrainId, Wagon};
use timetable_models::Journey;
use zeste::db::Db;
use zeste::prelude::*;

use crate::show;

/// A map, in the order of its keys.
fn sorted<K: Ord, V>(map: HashMap<K, V>) -> BTreeMap<K, V> {
    map.into_iter().collect()
}

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: page
    let journeys = db
        .all(&Query::<Journey>::new().order_by([Journey::id().asc()]))
        .await?;

    let trains: HashMap<TrainId, Train> = db
        .load_one(Query::<Train>::new(), journeys.iter().map(|j| j.train_id))
        .await?;

    for journey in &journeys {
        let train = &trains[&journey.train_id];
        println!("{} by {}", journey.code, train.name);
    }
    // ANCHOR_END: page
    show::rows(
        "loading-page",
        journeys
            .iter()
            .map(|j| format!("{} by {}", j.code, trains[&j.train_id].name)),
    );

    // ANCHOR: one
    let trains = db.load_one(Query::<Train>::new(), [1, 2, 2]).await?;
    // ANCHOR_END: one
    show::value(
        "loading-one",
        sorted(trains)
            .into_iter()
            .map(|(k, t)| (k, t.name))
            .collect::<Vec<_>>(),
    );

    // ANCHOR: many
    let by_train: HashMap<TrainId, Vec<Wagon>> = db
        .load_many(
            Query::<Wagon>::new().order_by([Wagon::position().asc()]),
            Wagon::train_id(),
            [1, 2, 99, 2],
        )
        .await?;
    // ANCHOR_END: many
    show::value(
        "loading-many",
        sorted(by_train)
            .into_iter()
            .map(|(k, w)| (k, w.iter().map(|w| w.id).collect::<Vec<_>>()))
            .collect::<Vec<_>>(),
    );

    // ANCHOR: m2m
    let groups: HashMap<UserId, Vec<Group>> = db
        .load_m2m(
            Query::<Group>::new().order_by([Group::slug().asc()]),
            &USER_GROUPS,
            [3, 4, 5],
        )
        .await?;
    // ANCHOR_END: m2m
    show::value(
        "loading-m2m",
        sorted(groups)
            .into_iter()
            .map(|(k, g)| (k, g.into_iter().map(|g| g.slug).collect::<Vec<_>>()))
            .collect::<Vec<_>>(),
    );

    // ANCHOR: ids
    // The link table alone; `true`: in the order the links were made.
    let ids: HashMap<UserId, Vec<GroupId>> = db.load_m2m_ids(&USER_GROUPS, [3, 4, 5], true).await?;
    // ANCHOR_END: ids
    show::value("loading-ids", sorted(ids));
    // ANCHOR: ids-in
    // Through a query on the target, in its order (and only the targets it keeps).
    let ids = db
        .load_m2m_ids_in(
            Query::<Group>::new().order_by([Group::slug().desc()]),
            &USER_GROUPS,
            [4],
        )
        .await?;
    // ANCHOR_END: ids-in
    show::value("loading-ids-in", sorted(ids));
    Ok(())
}
