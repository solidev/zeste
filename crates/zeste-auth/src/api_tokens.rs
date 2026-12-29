//! Personal API tokens ([`Auth::api_tokens`](crate::Auth::api_tokens)):
//! a long-lived token a user makes for a script, a CI, another service,
//! named, revocable, and sent as any token (`Authorization: Bearer
//! zeste_…`, or DRF's `Authorization: Token zeste_…`). GitHub's personal
//! access tokens, DRF's `TokenAuthentication` with names.
//!
//! The token is shown once, when it is made; the table keeps its SHA-256
//! (a token of 256 random bits needs no salt nor a slow hash) and its
//! first characters, to tell the tokens apart in a list. A token is the
//! user's: an inactive user's tokens are refused, as their passwords are.

use jiff::Timestamp;
use sha2::{Digest, Sha256};
use zeste::api::ApiError;
use zeste::prelude::*;

/// What every token starts with: a secret scanner (GitHub's) can match
/// it, and the authenticator tells it from a JWT.
pub const TOKEN_PREFIX: &str = "zeste_";

/// A personal API token: `zeste_auth_api_token`.
#[derive(Debug, Clone, Model)]
#[model(table = "zeste_auth_api_token")]
pub struct ApiTokenRow {
    /// The row's key: what `DELETE {prefix}/tokens/{id}` names.
    pub id: i64,
    /// Its user.
    #[column(index, sql = "bigint")]
    // A `uuid` for a user model keyed by one (`migrations_uuid`).
    pub user_id: zeste::query::UserKey,
    /// The name its user gave it ("CI", "the backup script").
    #[column(max_length = 100)]
    pub name: String,
    /// Its first characters (`zeste_4fQx`): how a list tells it apart.
    #[column(max_length = 16)]
    pub prefix: String,
    /// The SHA-256 of the token, in hexadecimal.
    #[column(max_length = 64, unique)]
    pub hash: String,
    /// When it was made.
    pub created: Timestamp,
    /// When it stops being accepted; never when none.
    pub expires: Option<Timestamp>,
    /// When it was last used, to the hour (a list shows the tokens no
    /// script uses any more); never when none.
    pub last_used: Option<Timestamp>,
    /// It may only read (`GET`, `HEAD`, `OPTIONS`): its scope.
    #[column(default = false, db_default = "false")]
    pub read_only: bool,
    /// The paths it may call, by prefix (`/api/documents`); every path
    /// when empty: its scope.
    #[column(db_default = "'{}'")]
    pub paths: Vec<String>,
}

impl ApiTokenRow {
    /// What the token limits its user to, if anything: given to the
    /// identity ([`zeste::api::scope::Scope`]), checked before the rules.
    pub fn scope(&self) -> Option<zeste::api::scope::Scope> {
        let scope = zeste::api::scope::Scope {
            read_only: self.read_only,
            paths: self.paths.clone(),
        };
        (scope != zeste::api::scope::Scope::default()).then_some(scope)
    }
}

/// A new token: the text given to its user once, the characters a list
/// shows, its hash.
pub(crate) fn mint() -> (String, String, String) {
    use base64::Engine as _;
    let bytes: [u8; 32] = rand::random();
    let secret = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    let token = format!("{TOKEN_PREFIX}{secret}");
    let prefix = token.chars().take(TOKEN_PREFIX.len() + 4).collect();
    let hash = hash(&token);
    (token, prefix, hash)
}

/// The SHA-256 of a token, in hexadecimal.
fn hash(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Is this credential a personal token (not a JWT)?
pub(crate) fn is_api_token(credential: &str) -> bool {
    credential.starts_with(TOKEN_PREFIX)
}

/// The token that exists and has not expired, its use noted.
pub(crate) async fn token_of(db: &Db, token: &str) -> Result<Option<ApiTokenRow>, ApiError> {
    let query = Query::<ApiTokenRow>::new()
        .filter(ApiTokenRow::hash().eq(hash(token)))
        .filter(ApiTokenRow::expires().is_null() | ApiTokenRow::expires().gt(Timestamp::now()));
    let Some(row) = db.first(&query).await? else {
        return Ok(None);
    };
    note_use(db, &row).await;
    Ok(Some(row))
}

/// Notes that `row` was used: at most once an hour (a script calling a
/// thousand times an hour writes once), and only on the primary (a
/// request read on a replica does not write; the next one on the primary
/// will). A failure is logged, never the request's.
async fn note_use(db: &Db, row: &ApiTokenRow) {
    let now = Timestamp::now();
    let fresh = row
        .last_used
        .is_some_and(|used| now - used < jiff::SignedDuration::from_hours(1));
    if fresh || db.is_read_only() {
        return;
    }
    let update = Update::<ApiTokenRow>::new()
        .set(ApiTokenRow::last_used(), Some(now))
        .filter(ApiTokenRow::id().eq(row.id));
    if let Err(error) = db.execute(&update).await {
        tracing::warn!(target: "zeste_auth", %error, "a token's last use not noted");
    }
}
