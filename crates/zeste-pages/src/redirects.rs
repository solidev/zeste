//! [`Redirects`]: old addresses moved (301) or gone (410), read from a
//! table of zeste's, `zeste_redirect`, before a site answers its 404 page:
//! the URLs of removed sections, the slugs that changed.
//!
//! The table is read once, kept in memory, and read again after
//! [`Redirects::every`] (a minute): a row written is followed within that
//! time, in every process.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use zeste::db::locks::Held as _;

use zeste::api::{Answer, Plugin, Setup};
use zeste::db::Db;
use zeste::migrations::Domain;
use zeste::prelude::*;

/// A row of `zeste_redirect`: a path, where it went (none: it is gone).
#[derive(Debug, Clone, Model)]
#[model(table = "zeste_redirect", manual_key)]
pub struct RedirectRow {
    /// The old path, as a request has it: `/produits/creme-x`.
    #[column(max_length = 2048)]
    pub id: String,
    /// Where it is now (a path, or a URL); `None`: gone, a 410.
    #[column(max_length = 2048)]
    pub target: Option<String>,
    /// 301 (moved for good: the default) or 302; ignored for a gone page.
    #[column(db_default = "301")]
    pub status: i32,
}

/// The domain of `zeste_redirect`: its table and migrations.
pub fn migrations() -> Domain {
    Domain::embedded(
        "zeste_redirect",
        concat!(env!("CARGO_MANIFEST_DIR"), "/migrations/redirects"),
        include!("../migrations/redirects/embedded.rs"),
        vec![zeste::schema::Table::of::<RedirectRow>()],
    )
}

/// The redirects plugin: a table of old paths, read before a 404 page
/// (book: "Pages", "Redirects").
#[derive(Clone)]
pub struct Redirects {
    inner: Arc<Inner>,
}

/// The table's rows by their path.
type Rows = Arc<HashMap<String, RedirectRow>>;

struct Inner {
    every: Duration,
    /// The table as read, and when.
    read: Mutex<Option<(Instant, Rows)>>,
}

impl Default for Redirects {
    fn default() -> Redirects {
        Redirects::new()
    }
}

impl Redirects {
    /// The table, read again every minute.
    pub fn new() -> Redirects {
        Redirects::every(Duration::from_secs(60))
    }

    /// The table, read again after `every`.
    pub fn every(every: Duration) -> Redirects {
        Redirects {
            inner: Arc::new(Inner {
                every,
                read: Mutex::new(None),
            }),
        }
    }

    /// The answer of `path` when the table names it: a redirection, or a
    /// 410; `None` otherwise.
    pub async fn answer(&self, db: &Db, path: &str) -> Option<Answer> {
        let rows = self.rows(db).await;
        let row = rows
            .get(path)
            .or_else(|| rows.get(path.trim_end_matches('/')))?;
        Some(match &row.target {
            Some(target) => {
                let mut answer = Answer::new(if row.status == 302 { 302 } else { 301 });
                answer.set_header("location", target);
                answer
            }
            None => {
                let mut answer = Answer::new(410);
                answer.set_header("content-type", "text/html; charset=utf-8");
                answer.body = b"<!doctype html><title>Gone</title><h1>Gone</h1>".to_vec();
                answer
            }
        })
    }

    /// The table, as kept; read again when older than `every`.
    async fn rows(&self, db: &Db) -> Rows {
        if let Some((at, rows)) = self.inner.read.held().as_ref()
            && at.elapsed() < self.inner.every
        {
            return rows.clone();
        }
        let rows = match db.all(&Query::<RedirectRow>::new()).await {
            Ok(rows) => rows.into_iter().map(|row| (row.id.clone(), row)).collect(),
            Err(error) => {
                tracing::warn!(target: "zeste::pages", "the redirects could not be read: {error}");
                HashMap::new()
            }
        };
        let rows = Arc::new(rows);
        *self.inner.read.held() = Some((Instant::now(), rows.clone()));
        rows
    }

    /// Forgets the table as read: the next request reads it again (a
    /// test, or a command that wrote rows).
    pub fn forget(&self) {
        *self.inner.read.held() = None;
    }
}

impl Plugin for Redirects {
    fn install(self, setup: &mut Setup<'_>) {
        setup.models(migrations()).service(self);
    }
}
