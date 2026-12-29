//! How the sample signs users in: `Authorization: Bearer <token>`, the
//! token being a column of the user. Enough to give the permissions someone
//! to look at; a real application would check a signed token here.

use accounts_models::{Group, USER_GROUPS, User};
use zeste::api::{ApiError, Authenticate, BoxFuture, Identity};
use zeste::prelude::*;

pub struct TokenAuth;

impl Authenticate for TokenAuth {
    fn authenticate<'a>(
        &'a self,
        db: &'a Db,
        authorization: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<Identity>, ApiError>> {
        Box::pin(async move {
            let Some(token) = authorization.and_then(|h| h.strip_prefix("Bearer ")) else {
                return Ok(None);
            };
            let user = db
                .first(&Query::<User>::new().filter(User::token().eq(token.trim())))
                .await?
                .ok_or(ApiError::Unauthorized)?;
            let groups = db
                .load_m2m(Query::<Group>::new(), &USER_GROUPS, [user.id])
                .await?
                .remove(&user.id)
                .unwrap_or_default();
            // The groups by key too: what the grants of objects name.
            let group_ids = groups.iter().map(|g| g.id.into_raw()).collect();
            Ok(Some(Identity {
                id: user.id.into_raw().into(),
                is_superuser: user.is_superuser,
                is_staff: user.is_staff,
                groups: groups.into_iter().map(|g| g.slug).collect(),
                group_ids,
                ..Default::default()
            }))
        })
    }
}
