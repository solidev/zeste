//! Writing: updates, inserts and deletes of a model, and hand-written
//! statements.
//!
//! A model's write is refused on another database or a read-only `Db`
//! (`writes`, in `postgres.rs`) before it is rendered; the statement then
//! runs and is reported to the observers, its table marked as written.

use std::time::Instant;

use tokio_postgres::types::ToSql;
use zeste_query::dialect::Postgres;
use zeste_query::{Delete, Insert, Model, Sql, Update, Value};

use super::observe::Kind;
use super::row::{FromColumn, FromRow, get};
use super::{Db, Info, too_many};
use crate::Error;

impl Db {
    /// Runs an update; returns the number of rows changed.
    pub async fn execute<M: Model>(&self, update: &Update<M>) -> Result<u64, Error> {
        self.writes::<M>()?;
        let sql = update.render(&Postgres)?;
        self.execute_rendered(&sql, Info::of::<M>(Kind::Update))
            .await
    }

    /// Inserts a row; returns it as stored, defaults and generated key
    /// included. A key the database gives (an identity) is never sent:
    /// [`Db::bulk_restore`] writes rows with theirs.
    pub async fn insert<M: Model + FromRow>(&self, insert: &Insert<M>) -> Result<M, Error> {
        self.writes::<M>()?;
        // A uuid key that zeste makes is given here.
        let insert = insert.clone().with_made_key(self.uuid_keys());
        let rows = self
            .run(&insert.render(&Postgres)?, Info::of::<M>(Kind::Insert))
            .await?;
        let Some(row) = rows.first() else {
            return Err(no_row_returned::<M>());
        };
        M::from_row(row, 0)
    }

    /// Like [`Db::insert`], also giving the primary key of the new row, as
    /// the model holds it (`StationId`, a `Uuid`, a `String`).
    pub async fn insert_keyed<M: zeste_query::Keyed + FromRow>(
        &self,
        insert: &Insert<M>,
    ) -> Result<(zeste_query::KeyOf<M>, M), Error>
    where
        zeste_query::KeyOf<M>: FromColumn,
    {
        self.writes::<M>()?;
        let insert = insert.clone().with_made_key(self.uuid_keys());
        let rows = self
            .run(
                &insert.render_keyed(&Postgres)?,
                Info::of::<M>(Kind::Insert),
            )
            .await?;
        let Some(row) = rows.first() else {
            return Err(no_row_returned::<M>());
        };
        Ok((get(row, 0)?, M::from_row(row, 1)?))
    }

    /// Runs a delete; returns the number of rows removed.
    pub async fn delete<M: Model>(&self, delete: &Delete<M>) -> Result<u64, Error> {
        self.writes::<M>()?;
        let sql = delete.render(&Postgres)?;
        self.execute_rendered(&sql, Info::of::<M>(Kind::Delete))
            .await
    }

    /// Runs one hand-written statement with parameters (`$1`, `$2`, …);
    /// returns the number of rows changed.
    pub async fn execute_sql(&self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        self.execute_info(sql, params, Info::RAW).await
    }

    /// Runs a rendered write under the settings it carries.
    async fn execute_rendered(&self, sql: &Sql, info: Info) -> Result<u64, Error> {
        let body = async |db: &Db| db.execute_info(&sql.text, &sql.params, info).await;
        self.under(&sql.settings, body).await
    }

    pub(super) async fn execute_info(
        &self,
        sql: &str,
        params: &[Value],
        info: Info,
    ) -> Result<u64, Error> {
        // A statement by hand may write: wrapped, as a model's write.
        if self.wraps(info.kind.writes() || info.kind == Kind::Raw) {
            let body = async |db: &Db| db.execute_info(sql, params, info).await;
            return Box::pin(self.wrapped(body)).await;
        }
        let started = Instant::now();
        let result = async {
            too_many(params)?;
            let (params, client) = (Self::params(params), self.client().await?);
            let refs: Vec<&(dyn ToSql + Sync)> =
                params.iter().map(|p| p as &(dyn ToSql + Sync)).collect();
            let result = client.pg().execute(sql, &refs).await;
            client.done(result.is_ok()).await?;
            Ok(result?)
        }
        .await;
        self.report(info, sql, started, result.as_ref().copied());
        result
    }

    /// Refreshes the materialized view of `M`
    /// ([`Domain::materialized_view`](crate::migrations::Domain::materialized_view))
    /// without blocking its readers (`REFRESH MATERIALIZED VIEW
    /// CONCURRENTLY`: its unique index needed, the view filled once). The
    /// view is told written: the cache's entries that read it are stale.
    pub async fn refresh<M: Model>(&self) -> Result<(), Error> {
        self.refreshed::<M>("CONCURRENTLY ").await
    }

    /// The same, its readers waiting (`REFRESH MATERIALIZED VIEW`): a view
    /// without a unique index, or one never filled (`WITH NO DATA`).
    pub async fn refresh_blocking<M: Model>(&self) -> Result<(), Error> {
        self.refreshed::<M>("").await
    }

    async fn refreshed<M: Model>(&self, how: &str) -> Result<(), Error> {
        self.refresh_view(M::TABLE, how.is_empty()).await
    }

    /// The materialized view `name` refreshed, concurrently unless
    /// `blocking`: what a job that holds the view's name runs
    /// (`zeste::jobs::RefreshView`).
    pub async fn refresh_view(&self, name: &str, blocking: bool) -> Result<(), Error> {
        let how = if blocking { "" } else { "CONCURRENTLY " };
        let quoted = name.replace('"', "");
        self.batch_execute(&format!("REFRESH MATERIALIZED VIEW {how}\"{quoted}\""))
            .await?;
        self.record_write(interned(name));
        Ok(())
    }

    /// Runs raw SQL without parameters (migrations, seed data).
    pub async fn batch_execute(&self, sql: &str) -> Result<(), Error> {
        let own = matches!(sql, "BEGIN" | "COMMIT" | "ROLLBACK");
        if !own && self.wraps(true) {
            return Box::pin(self.wrapped(async |db: &Db| db.batch_execute(sql).await)).await;
        }
        let started = Instant::now();
        let result: Result<(), Error> = async {
            let client = self.client().await?;
            let result = client.pg().batch_execute(sql).await;
            client.done(result.is_ok()).await?;
            Ok(result?)
        }
        .await;
        // A transaction's own BEGIN and COMMIT are not statements to count.
        if !matches!(sql, "BEGIN" | "COMMIT" | "ROLLBACK") {
            self.report(Info::RAW, sql, started, result.as_ref().map(|_| 0));
        }
        result
    }
}

/// An `INSERT … RETURNING` that gave no row: not what PostgreSQL does
/// for the inserts zeste writes. An error, should it happen.
fn no_row_returned<M: Model>() -> Error {
    Error::NotFound(format!("the insert into `{}` returned no row", M::TABLE))
}

/// A view's name as the observers keep a table's (`&'static str`): each
/// name leaked once.
fn interned(name: &str) -> &'static str {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static NAMES: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let names = NAMES.get_or_init(Mutex::default);
    let mut names = names
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(kept) = names.get(name) {
        return kept;
    }
    let kept: &'static str = Box::leak(name.to_owned().into_boxed_str());
    names.insert(kept);
    kept
}
