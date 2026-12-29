//! The blacklist: refresh tokens signed out, and the marks that refuse
//! every token a user had (simplejwt's `token_blacklist`, zeste's own
//! table).
//!
//! A row is one of two things:
//!
//! - a refresh token signed out (`POST /auth/logout`) or rotated
//!   (`.rotate_refresh()`), by its `jti`, kept until the token expires;
//! - a mark on a user (`jti` none, `issued_before` a time): every token
//!   of theirs issued before it is refused. Written when they sign out
//!   everywhere (`POST /auth/logout/all`) and when their password changes;
//!   kept as long as a refresh token issued before it lives.
//!
//! It is read when a refresh token is used, never for an access token
//! (simplejwt's behaviour): an access token lives until it expires.

use jiff::Timestamp;
use zeste::api::ApiError;
use zeste::prelude::*;

use crate::tokens::Claims;

/// A refresh token refused, or every token of a user issued before a
/// time: `zeste_auth_blacklist`.
#[derive(Debug, Clone, Model)]
#[model(table = "zeste_auth_blacklist")]
pub struct BlacklistRow {
    /// The row's key.
    pub id: i64,
    /// The refresh token's `jti`; none for a mark on the user.
    #[column(max_length = 64, unique)]
    pub jti: Option<String>,
    /// The user whose token or tokens are refused.
    #[column(index, sql = "bigint")]
    // A `uuid` for a user model keyed by one (`migrations_uuid`).
    pub user_id: zeste::query::UserKey,
    /// A mark: the user's tokens issued before this time are refused.
    pub issued_before: Option<Timestamp>,
    /// When the row is no longer needed: the token's expiry, or, for a
    /// mark, the last expiry of a refresh token issued before it.
    #[column(index)]
    pub expires: Timestamp,
    /// When the row was written.
    pub created: Timestamp,
}

/// Is this refresh token refused: signed out, or issued before a mark on
/// its user?
pub(crate) async fn refused(
    db: &Db,
    claims: &Claims,
    user: zeste::query::UserKey,
) -> Result<bool, ApiError> {
    let found: Vec<(i64,)> = db
        .query_sql(
            "SELECT CAST(1 AS bigint) FROM zeste_auth_blacklist \
             WHERE jti = $1 OR (user_id = $2 AND issued_before > to_timestamp(CAST($3 AS bigint))) LIMIT 1",
            &[
                SqlValue::Text(claims.jti.clone()),
                user.value(),
                SqlValue::Int(claims.iat),
            ],
        )
        .await?;
    Ok(!found.is_empty())
}

/// Refuses the refresh token `claims` from now on. `false` when it already
/// was: two requests that sign out or rotate the same token, one wins.
pub(crate) async fn add(
    db: &Db,
    claims: &Claims,
    user: zeste::query::UserKey,
) -> Result<bool, ApiError> {
    let expires = Timestamp::from_second(claims.exp).unwrap_or(Timestamp::MAX);
    let added = db
        .execute_sql(
            "INSERT INTO zeste_auth_blacklist (jti, user_id, expires, created) \
             VALUES ($1, $2, $3, now()) ON CONFLICT (jti) DO NOTHING",
            &[
                SqlValue::Text(claims.jti.clone()),
                user.value(),
                SqlValue::Timestamp(expires),
            ],
        )
        .await?;
    db.wrote("zeste_auth_blacklist");
    Ok(added == 1)
}

/// Refuses every token of `user` issued until now: the mark, which
/// replaces the one before. `refresh` is how long a refresh token lives
/// (the mark is kept as long). Gives the mark's time.
///
/// A mark in the same second as the one before is put after the tokens
/// that one let through ([`issued_at`]: its second plus one): two
/// sign-outs within a second refuse what was signed in between.
pub(crate) async fn everywhere(
    db: &Db,
    user: zeste::query::UserKey,
    refresh: i64,
) -> Result<Timestamp, ApiError> {
    let now = match mark(db, user).await? {
        Some(before) if before.as_second() >= Timestamp::now().as_second() => {
            Timestamp::new(before.as_second() + 1, 1_000_000).unwrap_or_else(|_| Timestamp::now())
        }
        _ => Timestamp::now(),
    };
    db.delete(
        &Delete::<BlacklistRow>::new()
            .filter(BlacklistRow::user_id().eq(user))
            .filter(BlacklistRow::jti().is_null()),
    )
    .await?;
    db.insert(
        &Insert::<BlacklistRow>::new()
            .value(BlacklistRow::user_id(), user)
            .value(BlacklistRow::issued_before(), Some(now))
            .value(
                BlacklistRow::expires(),
                now + jiff::SignedDuration::from_secs(refresh),
            )
            .value(BlacklistRow::created(), now),
    )
    .await?;
    Ok(now)
}

/// When a new token of `user` says it was issued (seconds): now, or the
/// second after their mark when the mark is in this second. A token says
/// its time in whole seconds, and the mark refuses those issued before it:
/// a sign-in in the same second as a sign-out everywhere (an admin's
/// command, then the user) would otherwise be refused its refresh token.
pub(crate) async fn issued_at(db: &Db, user: zeste::query::UserKey) -> Result<i64, ApiError> {
    let now = Timestamp::now().as_second();
    Ok(match mark(db, user).await? {
        Some(mark) if mark.as_second() >= now => mark.as_second() + 1,
        _ => now,
    })
}

/// The time of `user`'s mark, when they have one.
async fn mark(db: &Db, user: zeste::query::UserKey) -> Result<Option<Timestamp>, ApiError> {
    let row = db
        .first(
            &Query::<BlacklistRow>::all()
                .filter(BlacklistRow::user_id().eq(user))
                .filter(BlacklistRow::jti().is_null()),
        )
        .await?;
    Ok(row.and_then(|row| row.issued_before))
}

/// Deletes the rows no token needs any more: `auth-clean`
/// (simplejwt's `flushexpiredtokens`).
pub(crate) async fn clean(db: &Db) -> Result<u64, zeste::db::Error> {
    db.delete(&Delete::<BlacklistRow>::new().filter(BlacklistRow::expires().lt(Timestamp::now())))
        .await
}
