//! A browser kept signed in ([`Cookies`](crate::Cookies)): a request
//! whose access cookie is missing or expired is given a new access token
//! from its refresh cookie, checked as `token/refresh` checks it (the
//! signature, the blacklist, the user's mark, an active user).
//!
//! The refresh token is never rotated here: a page and its fragments,
//! asked at once, would refuse each other's.

use zeste::api::session::{Outcome, Renewal};
use zeste::api::{BoxFuture, Request};
use zeste::prelude::*;

use crate::{AuthUser, Routes};

impl<U: AuthUser> Renewal for Routes<U> {
    fn renew<'a>(&'a self, db: &'a Db, request: &'a Request) -> BoxFuture<'a, Outcome> {
        Box::pin(async move {
            let Some(cookies) = self.config.cookies.as_ref().filter(|c| c.renewal) else {
                return Outcome::Kept;
            };
            // Valid, or another authenticator's: it says.
            let kept = cookies.access_of(request).is_some_and(|access| {
                !crate::tokens::looks_like_jwt(access)
                    || self.config.jwt.check(access, "access").is_some()
            });
            let Some(refresh) = cookies.refresh_of(request).filter(|_| !kept) else {
                return Outcome::Kept;
            };
            match self.new_access(db, refresh).await {
                Ok(access) => Outcome::Renewed {
                    cookies: vec![cookies.renewed(&access, self.config.access)],
                    access,
                },
                // The database's failure is not the session's end.
                Err(refused) if refused.status >= 500 => Outcome::Kept,
                Err(_) => Outcome::Ended,
            }
        })
    }

    fn cleared(&self) -> Vec<String> {
        let cookies = self.config.cookies.as_ref();
        cookies.map_or_else(Vec::new, |c| c.cleared(&self.config.prefix))
    }
}
