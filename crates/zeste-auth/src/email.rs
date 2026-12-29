//! Email verification ([`Auth::verify_email`](crate::Auth::verify_email)):
//! the address a user changes to, kept aside until they confirm it from
//! the mail sent to it. The user's own row keeps the old address until
//! then.

use jiff::Timestamp;
use rand::Rng;
use sha2::{Digest, Sha256};
use zeste::api::ApiError;
use zeste::prelude::*;

/// An address waiting for its confirmation: `zeste_auth_email`, one per
/// user (a new change replaces it).
#[derive(Debug, Clone, Model)]
#[model(table = "zeste_auth_email")]
pub struct PendingEmail {
    /// The row's key.
    pub id: i64,
    /// The user who asked for the change.
    #[column(unique, sql = "bigint")]
    // A `uuid` for a user model keyed by one (`migrations_uuid`).
    pub user_id: zeste::query::UserKey,
    /// The new address.
    #[column(max_length = 254)]
    pub email: String,
    /// The token's hash (SHA-256, hex): the token itself is only in the
    /// mail.
    #[column(max_length = 64, unique)]
    pub hash: String,
    /// When the token stops working (a reset token's lifetime).
    #[column(index)]
    pub expires: Timestamp,
    /// When the change was asked.
    pub created: Timestamp,
}

/// The hash a token is kept as: SHA-256, in hex.
fn hash(token: &str) -> String {
    let digest = Sha256::digest(format!("zeste-auth-email|{token}").as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Keeps `email` aside for `user`, valid `ttl` seconds, replacing what
/// was pending: gives the token to mail.
pub(crate) async fn pending(
    db: &Db,
    user: zeste::query::UserKey,
    email: &str,
    ttl: i64,
) -> Result<String, ApiError> {
    let token: String = {
        let mut rng = rand::rng();
        (0..32)
            .map(|_| {
                const ALPHABET: &[u8] =
                    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
                char::from(ALPHABET[rng.random_range(0..ALPHABET.len())])
            })
            .collect()
    };
    let now = Timestamp::now();
    db.delete(&Delete::<PendingEmail>::new().filter(PendingEmail::user_id().eq(user)))
        .await?;
    db.insert(
        &Insert::<PendingEmail>::new()
            .value(PendingEmail::user_id(), user)
            .value(PendingEmail::email(), email.to_owned())
            .value(PendingEmail::hash(), hash(&token))
            .value(
                PendingEmail::expires(),
                now + jiff::SignedDuration::from_secs(ttl),
            )
            .value(PendingEmail::created(), now),
    )
    .await?;
    Ok(token)
}

/// The address `token` confirms and its user, taken out (a token is used
/// once); none for a token unknown or expired.
pub(crate) async fn take(db: &Db, token: &str) -> Result<Option<PendingEmail>, ApiError> {
    let found = db
        .first(&Query::<PendingEmail>::new().filter(PendingEmail::hash().eq(hash(token.trim()))))
        .await?;
    let Some(row) = found else {
        return Ok(None);
    };
    db.delete(&Delete::<PendingEmail>::new().filter(PendingEmail::id().eq(row.id)))
        .await?;
    Ok((row.expires > Timestamp::now()).then_some(row))
}

/// Deletes the addresses no longer confirmable: `auth-clean`.
pub(crate) async fn clean(db: &Db) -> Result<u64, zeste::db::Error> {
    db.delete(&Delete::<PendingEmail>::new().filter(PendingEmail::expires().lt(Timestamp::now())))
        .await
}
