//! Events between processes (`zeste::events`), on PostgreSQL's
//! notifications: a publication in a transaction leaves at its commit, or
//! never; two subscribers of a topic both receive it, another topic's
//! does not; a value over the limit is refused; another pool (another
//! process) reaches this one's subscribers; a topic forgotten with its last
//! subscriber; a topic is its schema's (two tests on schemas of their own
//! do not hear each other).
#![cfg(feature = "events")]

use std::time::Duration;

use serde::{Deserialize, Serialize};
use zeste::events::Events;
use zeste::prelude::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Progress {
    done: u32,
    of: u32,
}

async fn db(schema: &str) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    Some(Db::connect_fresh_schema(&url, schema).await.unwrap())
}

/// The next event, if one comes within half a second.
async fn next(events: &mut zeste::events::EventStream<Progress>) -> Option<Progress> {
    tokio::time::timeout(Duration::from_millis(500), events.next())
        .await
        .ok()
        .flatten()
}

#[tokio::test]
async fn an_event_leaves_with_its_transaction() {
    let Some(db) = db("zeste_events_tx").await else {
        return;
    };
    let events = Events::new();
    let topic = format!("run:tx:{}", std::process::id());
    let mut first = events.subscribe::<Progress>(&db, &topic).await.unwrap();
    let mut second = events.subscribe::<Progress>(&db, &topic).await.unwrap();
    let mut other = events
        .subscribe::<Progress>(&db, &format!("{topic}:other"))
        .await
        .unwrap();
    // Rolled back: never sent.
    let tx = db.begin().await.unwrap();
    Events::publish(tx.db(), &topic, &Progress { done: 1, of: 2 })
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(next(&mut first).await, None);
    // Committed: both subscribers have it, the other topic's has not.
    let tx = db.begin().await.unwrap();
    Events::publish(tx.db(), &topic, &Progress { done: 2, of: 2 })
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let done = Some(Progress { done: 2, of: 2 });
    assert_eq!(next(&mut first).await, done);
    assert_eq!(next(&mut second).await, done);
    assert_eq!(next(&mut other).await, None);
}

#[tokio::test]
async fn another_process_reaches_the_subscribers() {
    let Some(db) = db("zeste_events_other").await else {
        return;
    };
    // Another pool: what a job in `jobs-work` publishes with.
    let url = zeste::db::testing::database_url().unwrap();
    let worker = Db::connect_with_schema(&url, "zeste_events_other").unwrap();
    let events = Events::new();
    let topic = format!("run:other:{}", std::process::id());
    let mut stream = events.subscribe::<Progress>(&db, &topic).await.unwrap();
    for done in 1..=3 {
        Events::publish(&worker, &topic, &Progress { done, of: 3 })
            .await
            .unwrap();
    }
    for done in 1..=3 {
        assert_eq!(next(&mut stream).await, Some(Progress { done, of: 3 }));
    }
    // An event of another type: skipped.
    Events::publish(&worker, &topic, &"not a progress")
        .await
        .unwrap();
    Events::publish(&worker, &topic, &Progress { done: 4, of: 4 })
        .await
        .unwrap();
    assert_eq!(next(&mut stream).await, Some(Progress { done: 4, of: 4 }));
}

#[tokio::test]
async fn a_value_over_the_limit_is_refused() {
    let Some(db) = db("zeste_events_limit").await else {
        return;
    };
    let large = "x".repeat(8_000);
    let refused = Events::publish(&db, "big", &large).await.unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("over the 7900 an event carries"),
        "{refused}"
    );
    assert!(
        Events::publish(&db, "small", &"x".repeat(7_000))
            .await
            .is_ok()
    );
}

/// One topic in two schemas (two tests at once): each subscriber hears
/// its schema's publications only.
#[tokio::test]
async fn a_topic_is_its_schema_s() {
    let (Some(a), Some(b)) = (db("zeste_events_a").await, db("zeste_events_b").await) else {
        return;
    };
    let events = Events::new();
    let mut in_a = events.subscribe::<Progress>(&a, "project:1").await.unwrap();
    let mut in_b = events.subscribe::<Progress>(&b, "project:1").await.unwrap();
    Events::publish(&a, "project:1", &Progress { done: 1, of: 1 })
        .await
        .unwrap();
    assert_eq!(next(&mut in_a).await, Some(Progress { done: 1, of: 1 }));
    assert_eq!(next(&mut in_b).await, None);
    Events::publish(&b, "project:1", &Progress { done: 2, of: 2 })
        .await
        .unwrap();
    assert_eq!(next(&mut in_b).await, Some(Progress { done: 2, of: 2 }));
    assert_eq!(next(&mut in_a).await, None);
}
