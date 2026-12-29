//! The plugin's own table, `zeste_audit`: its domain ([`migrations`]),
//! [`prune`], and [`TableSink`], the default [`Sink`](super::Sink). The
//! row, [`AuditRow`](super::AuditRow), is in `audit.rs`.

use jiff::{SignedDuration, Timestamp};

use super::{AuditRow, Entry, Sink};
use zeste::api::BoxFuture;
use zeste::db::Db;
use zeste::migrations::Domain;
use zeste::prelude::{Delete, Insert};

/// The domain of `zeste_audit`: its table and migrations.
pub fn migrations() -> Domain {
    Domain::embedded(
        "zeste_audit",
        concat!(env!("CARGO_MANIFEST_DIR"), "/migrations/audit"),
        include!("../migrations/audit/embedded.rs"),
        vec![zeste::schema::Table::of::<AuditRow>()],
    )
}

/// Deletes the entries older than `days`.
pub async fn prune(db: &Db, days: i64) -> Result<u64, zeste::db::Error> {
    let before = Timestamp::now()
        .checked_sub(SignedDuration::from_secs(days.saturating_mul(86_400)))
        // Longer ago than there are dates: nothing is older.
        .unwrap_or(Timestamp::UNIX_EPOCH);
    db.delete(&Delete::<AuditRow>::new().filter(AuditRow::timestamp().lt(before)))
        .await
}

/// Writes into `zeste_audit`, in one transaction per batch.
pub struct TableSink;

impl Sink for TableSink {
    fn write<'a>(&'a self, db: &'a Db, entries: &'a [Entry]) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let tx = db.begin().await.map_err(|e| e.to_string())?;
            for entry in entries {
                let insert = Insert::<AuditRow>::new()
                    .value(AuditRow::timestamp(), entry.timestamp)
                    .value(AuditRow::method(), entry.method.as_str())
                    .value(AuditRow::url(), truncate(&entry.url, 4096))
                    .value(AuditRow::resource(), entry.resource)
                    .value(AuditRow::operation(), entry.operation)
                    .value(AuditRow::object(), entry.object.clone())
                    .value(AuditRow::params(), entry.params.clone())
                    .value(AuditRow::status(), i32::from(entry.status))
                    .value(
                        AuditRow::duration(),
                        i64::try_from(entry.duration.as_micros()).unwrap_or(i64::MAX),
                    )
                    .value(AuditRow::user_id(), entry.user_id)
                    .value(AuditRow::ips(), entry.ips.clone())
                    .value(AuditRow::user_agent(), entry.user_agent.clone())
                    .value(
                        AuditRow::referrer(),
                        entry.referrer.as_deref().map(|r| truncate(r, 1024)),
                    )
                    .value(AuditRow::data(), entry.data.clone());
                tx.db().insert(&insert).await.map_err(|e| e.to_string())?;
            }
            tx.commit().await.map_err(|e| e.to_string())
        })
    }
}

fn truncate(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => text[..at].to_owned(),
        None => text.to_owned(),
    }
}
