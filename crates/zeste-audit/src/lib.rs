//! The audit log (zeste's feature `audit`, the crate `zeste-audit`, which
//! `zeste` re-exports as `zeste::audit`): one entry per resource call.
//!
//! It logs the calls made to the API, reads included: who called what,
//! when, with what answer. It is not a history of the objects' changes
//! (what `django-auditlog` or `django-simple-history` keep): an entry
//! holds the request, at most its body, never the object before or after.
//!
//! ```ignore
//! # // from: examples/services/src/lib.rs#audit
//! // Every call but the reads of the articles, into `zeste_audit`.
//! .with(zeste::audit::Audit::new().skip_reads::<articles::ArticleResource>())
//! ```
//!
//! An entry says what was called (method, URL, resource, operation,
//! object, parameters), by whom (user, addresses, user agent, referrer),
//! when, how long it took, and what it answered (status). The request's
//! body is not kept, unless a resource asks for it: then without its
//! secrets (`password`, `token`, `secret`, and the fields added with
//! [`Audit::secret`]), and cut past 16 KiB.
//!
//! Entries are not written by the request: they go into a bounded channel,
//! and a task writes them in batches (every second, or every 500). When
//! the channel is full, entries are dropped and counted, never waited for:
//! a request is not slowed by its own log.
//!
//! **Where**: by default the plugin's own table, `zeste_audit`, in a domain
//! `zeste_audit` it adds to the application (its migrations are applied
//! with the application's). An application whose table exists already
//! gives a [`Sink`] of its own ([`Audit::sink`]).
//!
//! **What is logged**, per resource: everything but the body by default.
//! In the application ([`Audit::skip`], [`Audit::skip_reads`],
//! [`Audit::write_bodies`], [`Audit::body`]), or on the resource,
//! `#[resource(options(audit = "skip"))]` (`skip`, `skip_reads`,
//! `write_bodies`, `body`, `no_body`). The application's setting wins.
//! [`Audit::skip_action`] takes one action out.
//!
//! This file holds [`Entry`], [`Sink`], [`Level`], [`Audit`] and its
//! settings, and [`AuditRow`]; the rest:
//!
//! - `plugin.rs`: the hook that makes the entries, the installation;
//! - `writer.rs`: the channel and the task that write the entries;
//! - `table.rs`: `zeste_audit`'s domain, [`prune`] and [`TableSink`].

// What the derives write, `::zeste::…`, is zeste's core: this crate is a
// plugin outside it (the book, "Plugins", "A plugin in its own crate").
extern crate zeste_core as zeste;

use std::any::TypeId;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use jiff::Timestamp;
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};

use zeste::api::BoxFuture;
use zeste::db::Db;
use zeste::prelude::{Json, Model};

#[doc(hidden)]
pub mod audit_checks;
mod plugin;
mod table;
mod writer;

pub use table::{TableSink, migrations, prune};

/// One call, as it is logged.
#[derive(Debug, Clone)]
pub struct Entry {
    /// When the call came in.
    pub timestamp: Timestamp,
    /// The HTTP method (`GET`, `POST`…).
    pub method: String,
    /// The path and its query string.
    pub url: String,
    /// The resource's path (`stations`).
    pub resource: &'static str,
    /// `list`, `retrieve`, `create`, `update`, `partial_update`, `destroy`,
    /// or an action's name.
    pub operation: &'static str,
    /// The object's id, for a call on one object.
    pub object: Option<String>,
    /// The query parameters, as an object of lists.
    pub params: Value,
    /// The answer's status.
    pub status: u16,
    /// How long the call took, its answer included.
    pub duration: Duration,
    /// The user who called; `None` for an anonymous call.
    pub user_id: Option<i64>,
    /// The client's addresses: those of `X-Forwarded-For` when the peer is
    /// a trusted proxy, then the peer's.
    pub ips: Vec<String>,
    /// The `User-Agent` header.
    pub user_agent: Option<String>,
    /// The `Referer` header.
    pub referrer: Option<String>,
    /// The body, when the resource keeps it.
    pub data: Option<Value>,
}

/// Where entries are written.
pub trait Sink: Send + Sync + 'static {
    /// Writes a batch of entries, in order; an error loses the batch (it is
    /// logged, not retried). Called by the plugin's task, or at once for a
    /// test's pinned database.
    fn write<'a>(&'a self, db: &'a Db, entries: &'a [Entry]) -> BoxFuture<'a, Result<(), String>>;
}

/// What is logged of one resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Nothing.
    Skip,
    /// Its writes, not its reads (lists, retrieves, actions that do not
    /// write).
    SkipReads,
    /// Its writes, with their body; not its reads.
    WriteBodies,
    /// Every call, without its body.
    NoBody,
    /// Every call, with its body.
    Body,
}

impl Level {
    fn parse(text: &str) -> Option<Level> {
        Some(match text {
            "skip" => Level::Skip,
            "skip_reads" => Level::SkipReads,
            "write_bodies" => Level::WriteBodies,
            "no_body" => Level::NoBody,
            "body" => Level::Body,
            _ => return None,
        })
    }

    /// Is a call logged, one that `writes` or not?
    fn logs(self, writes: bool) -> bool {
        match self {
            Level::Skip => false,
            Level::SkipReads | Level::WriteBodies => writes,
            Level::NoBody | Level::Body => true,
        }
    }

    /// Does an entry keep the request's body?
    fn keeps_body(self) -> bool {
        matches!(self, Level::Body | Level::WriteBodies)
    }
}

/// The audit log plugin: see the [module](self).
#[derive(Clone)]
pub struct Audit {
    inner: Arc<Inner>,
}

struct Inner {
    levels: Vec<(TypeId, Level)>,
    skipped: Vec<Skipped>,
    default: Level,
    secrets: Vec<String>,
    trusted: Trusted,
    capacity: usize,
    batch: usize,
    interval: Duration,
    sink: Arc<dyn Sink>,
    own_table: bool,
    sender: OnceLock<mpsc::Sender<Message>>,
    dropped: AtomicU64,
    written: AtomicU64,
}

/// An action taken out of the log ([`Audit::skip_action`]).
struct Skipped {
    host: TypeId,
    /// The host's type, for the sentence that says a wrong name.
    host_name: &'static str,
    action: String,
}

#[derive(Clone)]
enum Trusted {
    None,
    All,
    These(Vec<zeste::api::Proxy>),
}

enum Message {
    Entry(Box<Entry>),
    Flush(oneshot::Sender<()>),
}

impl Default for Audit {
    fn default() -> Self {
        Self::new()
    }
}

impl Audit {
    /// Every call logged, without its body, into `zeste_audit`.
    pub fn new() -> Audit {
        Audit {
            inner: Arc::new(Inner {
                levels: Vec::new(),
                skipped: Vec::new(),
                default: Level::NoBody,
                secrets: ["password", "token", "secret"].map(str::to_owned).to_vec(),
                trusted: Trusted::None,
                capacity: 10_000,
                batch: 500,
                interval: Duration::from_secs(1),
                sink: Arc::new(TableSink),
                own_table: true,
                sender: OnceLock::new(),
                dropped: AtomicU64::new(0),
                written: AtomicU64::new(0),
            }),
        }
    }

    #[allow(
        clippy::expect_used,
        reason = "a mistake of the application's start, said in words at the first run of anything"
    )]
    fn change(mut self, f: impl FnOnce(&mut Inner)) -> Audit {
        f(Arc::get_mut(&mut self.inner).expect("an Audit was cloned or installed before this setting: call the builder methods first, then clone it or give it to the application"));
        self
    }

    /// What is logged of `R`.
    pub fn level<R: zeste::api::Host>(self, level: Level) -> Audit {
        self.change(|inner| inner.levels.push((TypeId::of::<R>(), level)))
    }

    /// Nothing of `R`.
    pub fn skip<R: zeste::api::Host>(self) -> Audit {
        self.level::<R>(Level::Skip)
    }

    /// The writes of `R`, not its reads.
    pub fn skip_reads<R: zeste::api::Host>(self) -> Audit {
        self.level::<R>(Level::SkipReads)
    }

    /// The writes of `R`, with their body; not its reads.
    pub fn write_bodies<R: zeste::api::Host>(self) -> Audit {
        self.level::<R>(Level::WriteBodies)
    }

    /// Nothing of one action of `R` (`"preview"`), or of one of its
    /// operations (`"list"`, `"partial_update"`), whatever the level of
    /// `R`. A name `R` does not answer is said by `zeste check`.
    pub fn skip_action<R: zeste::api::Host>(self, action: &str) -> Audit {
        self.change(|inner| {
            inner.skipped.push(Skipped {
                host: TypeId::of::<R>(),
                host_name: std::any::type_name::<R>(),
                action: action.to_owned(),
            })
        })
    }

    /// Every call of `R`, with its body.
    pub fn body<R: zeste::api::Host>(self) -> Audit {
        self.level::<R>(Level::Body)
    }

    /// What is logged of the resources that say nothing.
    pub fn default_level(self, level: Level) -> Audit {
        self.change(|inner| inner.default = level)
    }

    /// A field never kept from a body, at any depth.
    pub fn secret(self, field: &str) -> Audit {
        self.change(|inner| inner.secrets.push(field.to_owned()))
    }

    /// `X-Forwarded-For` is read from these proxies only; without it, from
    /// the application's ([`Application::trusted_proxies`](zeste::Application::trusted_proxies)).
    /// Addresses or networks ([`Proxy`](zeste::api::Proxy)).
    pub fn trusted_proxies<P: Into<zeste::api::Proxy>>(
        self,
        proxies: impl IntoIterator<Item = P>,
    ) -> Audit {
        let proxies = proxies.into_iter().map(Into::into).collect();
        self.change(|inner| inner.trusted = Trusted::These(proxies))
    }

    /// `X-Forwarded-For` is read from any peer: behind a proxy that every
    /// request goes through, and that sets it.
    pub fn behind_proxy(self) -> Audit {
        self.change(|inner| inner.trusted = Trusted::All)
    }

    /// Entries are written by `batch`, at least every `interval`; past
    /// `capacity` waiting, they are dropped.
    pub fn batches(self, batch: usize, interval: Duration, capacity: usize) -> Audit {
        self.change(|inner| {
            inner.batch = batch.max(1);
            inner.interval = interval;
            inner.capacity = capacity.max(1);
        })
    }

    /// Writes the entries with `sink` rather than into `zeste_audit`; the
    /// plugin's table is then not created.
    pub fn sink(self, sink: impl Sink) -> Audit {
        self.change(|inner| {
            inner.sink = Arc::new(sink);
            inner.own_table = false;
        })
    }

    /// Entries dropped because the channel was full.
    pub fn dropped(&self) -> u64 {
        self.inner.dropped.load(Ordering::Relaxed)
    }

    /// Entries written.
    pub fn written(&self) -> u64 {
        self.inner.written.load(Ordering::Relaxed)
    }

    /// Waits until the entries logged so far are written: for a test, or
    /// before a process stops.
    pub async fn flush(&self) {
        let Some(sender) = self.inner.sender.get() else {
            return;
        };
        let (done, wait) = oneshot::channel();
        if sender.send(Message::Flush(done)).await.is_ok() {
            let _ = wait.await;
        }
    }
}

/// A row of `zeste_audit`.
#[derive(Debug, Clone, Model)]
#[model(table = "zeste_audit")]
#[index(on(resource, timestamp))]
pub struct AuditRow {
    /// The entry's key.
    pub id: i64,
    /// When the call came in.
    #[column(index)]
    pub timestamp: Timestamp,
    /// The HTTP method.
    #[column(max_length = 10)]
    pub method: String,
    /// The path and its query string, cut at 4,096 characters.
    #[column(max_length = 4096)]
    pub url: String,
    /// The resource's path.
    #[column(max_length = 255)]
    pub resource: String,
    /// The operation, or the action's name.
    #[column(max_length = 50)]
    pub operation: String,
    /// The object's id, for a call on one object.
    #[column(max_length = 255)]
    pub object: Option<String>,
    /// The query parameters, as an object of lists.
    pub params: Json,
    /// The answer's status.
    pub status: i32,
    /// In microseconds.
    pub duration: i64,
    /// The user who called; null for an anonymous call.
    #[column(index)]
    pub user_id: Option<i64>,
    /// The client's addresses, the peer's last.
    #[column(max_length = 45)]
    pub ips: Vec<String>,
    /// The `User-Agent` header.
    pub user_agent: Option<String>,
    /// The `Referer` header, cut at 1,024 characters.
    #[column(max_length = 1024)]
    pub referrer: Option<String>,
    /// The body, when the resource keeps it, without its secrets.
    pub data: Option<Json>,
}
