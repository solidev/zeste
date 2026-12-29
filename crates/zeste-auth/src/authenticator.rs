//! The plugin as the application's authenticator: a bearer token that is a
//! JWT is checked here (signature, expiry, an active user), its user given
//! their groups and the application's `identity` hook, kept a few seconds
//! when the application says so (`identity_cache.rs`); another goes to the
//! authenticator the application had.

use zeste::api::{ApiError, Authenticate, BoxFuture, Identity};
use zeste::prelude::*;
use zeste::query::UserKeyed;

use super::users::user_by_id;
use super::{AuthUser, Authenticator, Config, tokens};

/// The token of an `Authorization: Bearer …` header. The scheme is
/// case-insensitive (RFC 9110, section 11.1).
fn bearer(header: &str) -> Option<&str> {
    let (scheme, token) = header.trim_start().split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

/// A personal API token, `Bearer zeste_…` or DRF's `Token zeste_…`.
fn api_token(header: &str) -> Option<&str> {
    let (scheme, token) = header.trim_start().split_once(' ')?;
    let scheme = scheme.eq_ignore_ascii_case("bearer") || scheme.eq_ignore_ascii_case("token");
    let token = token.trim();
    (scheme && crate::api_tokens::is_api_token(token)).then_some(token)
}

impl<U: AuthUser> Authenticate for Authenticator<U> {
    fn authenticate<'a>(
        &'a self,
        db: &'a Db,
        authorization: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<Identity>, ApiError>> {
        Box::pin(async move {
            if self.config.api_tokens
                && let Some(token) = authorization.and_then(api_token)
            {
                let row = crate::api_tokens::token_of(db, token)
                    .await?
                    .ok_or(ApiError::Unauthorized)?;
                let mut identity = self.identity(db, row.user_id).await?;
                // A token made read-only or for some paths: checked
                // before the rules (`AppState::enter`).
                identity.scope = row.scope().map(std::sync::Arc::new);
                return Ok(Some(identity));
            }
            let Some(token) = authorization
                .and_then(bearer)
                .filter(|t| tokens::looks_like_jwt(t))
            else {
                let identity = self.fallback.authenticate(db, authorization).await?;
                // The Bearer scheme is the plugin's: a token neither it nor
                // the application's authenticator knows is wrong
                // credentials, a 401 (as simplejwt answers), not anonymous.
                // Another scheme (`Basic …`) is left to the application.
                if identity.is_none() && authorization.and_then(bearer).is_some() {
                    return Err(ApiError::Unauthorized);
                }
                return Ok(identity);
            };
            let claims = self
                .config
                .jwt
                .check(token, "access")
                .ok_or(ApiError::Unauthorized)?;
            let id: zeste::query::UserKey =
                claims.user_id.parse().map_err(|_| ApiError::Unauthorized)?;
            Ok(Some(self.identity(db, id).await?))
        })
    }

    fn wants_primary(&self) -> bool {
        self.cache.is_some() || self.fallback.wants_primary()
    }
}

impl<U: AuthUser> Authenticator<U> {
    /// The identity of the active user `id`, kept a few seconds when the
    /// application says so.
    async fn identity(&self, db: &Db, id: zeste::query::UserKey) -> Result<Identity, ApiError> {
        {
            let build = async |db: &Db| {
                let user = user_by_id::<U>(db, id)
                    .await?
                    .ok_or(ApiError::Unauthorized)?;
                if !user.is_active() {
                    return Err(ApiError::Unauthorized);
                }
                identity_of(&self.config, db, &user).await
            };
            // Kept a few seconds when the application says so.
            match &self.cache {
                Some(cache) if cache.applies(db) => cache.get_or_build(db, id, build).await,
                _ => build(db).await,
            }
        }
    }
}

/// Who `user` is to a request: their flags, their groups, what the
/// application's `identity` hook adds.
pub(super) async fn identity_of<U: AuthUser>(
    config: &Config<U>,
    db: &Db,
    user: &U,
) -> Result<Identity, ApiError> {
    let id = user.key().user_key();
    let (groups, group_ids) = config.groups.memberships(db, id).await?;
    let identity = Identity {
        id,
        is_superuser: user.is_superuser(),
        is_staff: user.is_staff(),
        groups,
        group_ids,
        data: None,
        scope: None,
    };
    match &config.identity {
        Some(hook) => hook(db, user, identity).await,
        None => Ok(identity),
    }
}

#[cfg(test)]
mod tests;
