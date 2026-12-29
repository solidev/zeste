//! Where a user's groups come from: [`AuthGroups`], the slugs the rules'
//! `group(..)` read, given to a request's identity by the authenticator
//! (`authenticator.rs`); [`NoGroups`], the default, and [`SlugGroups`],
//! Django's `user.groups` through a link table.

use zeste::api::{ApiError, BoxFuture};
use zeste::prelude::SqlValue as Value_;
use zeste::prelude::*;

/// Where a user's groups come from: the slugs the rules' `group(..)` read.
pub trait AuthGroups: Send + Sync + 'static {
    /// The slugs of the groups of the user `user`: read at each request a
    /// token signs in.
    fn groups<'a>(
        &'a self,
        db: &'a Db,
        user: zeste::query::UserKey,
    ) -> BoxFuture<'a, Result<Vec<String>, ApiError>>;

    /// The user's groups by their slugs and by their keys: what a request's
    /// identity holds (`Identity::groups`, `Identity::group_ids`, which the
    /// grants of objects name). By default the slugs alone.
    fn memberships<'a>(
        &'a self,
        db: &'a Db,
        user: zeste::query::UserKey,
    ) -> BoxFuture<'a, Memberships> {
        Box::pin(async move { Ok((self.groups(db, user).await?, Default::default())) })
    }

    /// Every group there is, by its slug, when that can be told: what
    /// `dbcheck` compares with the slugs the rules name. `None` by
    /// default: nothing is compared.
    fn all<'a>(&'a self, _db: &'a Db) -> BoxFuture<'a, Result<Option<Vec<String>>, ApiError>> {
        Box::pin(async { Ok(None) })
    }

    /// Puts `user` in the group `slug`: for a test's users
    /// (`t.user("alice").groups(["drivers"])`). Refused by default.
    fn add<'a>(
        &'a self,
        _db: &'a Db,
        _user: zeste::query::UserKey,
        slug: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        Box::pin(async move {
            Err(ApiError::Internal(format!(
                "these groups cannot be given to a user (the group `{slug}`): its AuthGroups \
                 does not write them"
            )))
        })
    }
}

/// Groups' keys read back, as one [`GroupKeys`](zeste::query::GroupKeys):
/// integers, or UUIDs.
fn group_keys(keys: impl Iterator<Item = zeste::query::UserKey>) -> zeste::query::GroupKeys {
    let (mut ints, mut uuids) = (Vec::new(), Vec::new());
    for key in keys {
        match key {
            zeste::query::UserKey::Int(id) => ints.push(id),
            zeste::query::UserKey::Uuid(id) => uuids.push(id),
        }
    }
    match uuids.is_empty() {
        true => zeste::query::GroupKeys::Int(ints),
        false => zeste::query::GroupKeys::Uuid(uuids),
    }
}

/// A user's groups: their slugs, their keys.
pub type Memberships = Result<(Vec<String>, zeste::query::GroupKeys), ApiError>;

/// No groups.
pub struct NoGroups;

impl AuthGroups for NoGroups {
    fn groups<'a>(
        &'a self,
        _: &'a Db,
        _: zeste::query::UserKey,
    ) -> BoxFuture<'a, Result<Vec<String>, ApiError>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

/// Groups through a link table, by their slugs: Django's `user.groups`.
pub struct SlugGroups {
    sql: String,
    /// The slugs and the keys, in one read.
    both: String,
    all: String,
    add: String,
}

impl SlugGroups {
    /// `link` (`accounts_user_groups`) joins `user` (`user_id`) to `group`
    /// (`group_id`), the key of `groups` (`accounts_group`), whose column
    /// `slug` is what the rules name.
    pub fn new(link: &str, user: &str, group: &str, groups: &str, slug: &str) -> SlugGroups {
        let q = |s: &str| format!("\"{}\"", s.replace('"', ""));
        SlugGroups {
            sql: format!(
                "SELECT CAST(g.{slug} AS text) FROM {link} l JOIN {groups} g ON g.id = l.{group} WHERE l.{user} = $1 ORDER BY 1",
                slug = q(slug),
                link = q(link),
                groups = q(groups),
                group = q(group),
                user = q(user),
            ),
            both: format!(
                "SELECT CAST(g.{slug} AS text), CAST(g.id AS text) FROM {link} l \
                 JOIN {groups} g ON g.id = l.{group} WHERE l.{user} = $1 ORDER BY 1",
                slug = q(slug),
                link = q(link),
                groups = q(groups),
                group = q(group),
                user = q(user),
            ),
            all: format!(
                "SELECT CAST({} AS text) FROM {} ORDER BY 1",
                q(slug),
                q(groups)
            ),
            add: format!(
                "INSERT INTO {link} ({user}, {group}) SELECT $1, g.id FROM {groups} g \
                 WHERE CAST(g.{slug} AS text) = $2",
                slug = q(slug),
                link = q(link),
                groups = q(groups),
                group = q(group),
                user = q(user),
            ),
        }
    }
}

impl AuthGroups for SlugGroups {
    fn groups<'a>(
        &'a self,
        db: &'a Db,
        user: zeste::query::UserKey,
    ) -> BoxFuture<'a, Result<Vec<String>, ApiError>> {
        Box::pin(async move {
            let rows: Vec<(String,)> = db.query_sql(&self.sql, &[user.value()]).await?;
            Ok(rows.into_iter().map(|r| r.0).collect())
        })
    }

    fn memberships<'a>(
        &'a self,
        db: &'a Db,
        user: zeste::query::UserKey,
    ) -> BoxFuture<'a, Memberships> {
        Box::pin(async move {
            // The keys read as text: the group model's are integers or
            // UUIDs, whichever it has.
            let rows: Vec<(String, String)> = db.query_sql(&self.both, &[user.value()]).await?;
            let (slugs, keys): (Vec<String>, Vec<String>) = rows.into_iter().unzip();
            let keys = keys.iter().filter_map(|k| zeste::query::UserKey::parse(k));
            Ok((slugs, group_keys(keys)))
        })
    }

    fn all<'a>(&'a self, db: &'a Db) -> BoxFuture<'a, Result<Option<Vec<String>>, ApiError>> {
        Box::pin(async move {
            let rows: Vec<(String,)> = db.query_sql(&self.all, &[]).await?;
            Ok(Some(rows.into_iter().map(|r| r.0).collect()))
        })
    }

    fn add<'a>(
        &'a self,
        db: &'a Db,
        user: zeste::query::UserKey,
        slug: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        Box::pin(async move {
            let added = db
                .execute_sql(&self.add, &[user.value(), Value_::Text(slug.to_owned())])
                .await?;
            match added {
                0 => Err(ApiError::Internal(format!(
                    "no group has the slug `{slug}`: create it first (a fixture, the seed)"
                ))),
                _ => Ok(()),
            }
        })
    }
}
