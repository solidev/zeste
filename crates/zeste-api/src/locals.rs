//! What the application tells the database of each request's user
//! (`Application::locals`): the [`Locals`] every
//! transaction of the request starts with, so that a trigger knows who
//! writes. Built once per request, from its identity; held by the
//! request's `Db`.

use std::sync::Arc;

use zeste_db::Locals;

use crate::auth::Identity;

/// The application's hook from a request's identity (none: anonymous) to
/// its settings: a service, read by the requests and by plugins that write
/// for a user before a request knows them (zeste-auth's sign-in).
#[derive(Clone)]
pub struct RequestLocals(pub Arc<LocalsOf>);

/// The hook: a request's identity to its settings.
pub type LocalsOf = dyn Fn(Option<&Identity>) -> Locals + Send + Sync;

impl RequestLocals {
    /// The settings of a request made by `user`.
    pub fn of(&self, user: Option<&Identity>) -> Locals {
        (self.0)(user)
    }

    /// What `zeste check` refuses: a name without a dot (PostgreSQL's own
    /// settings are not for this; a custom one is `app.user_id`), and a
    /// name set for a user and not for an anonymous request or back (an
    /// anonymous transaction after a user's, on one connection, would keep
    /// the user's value).
    pub fn problems(&self) -> Vec<String> {
        let anonymous = self.of(None);
        let user = self.of(Some(&Identity {
            id: 1.into(),
            ..Identity::default()
        }));
        let names = |l: &Locals| l.settings().iter().map(|(n, _)| *n).collect::<Vec<_>>();
        let (a, u) = (names(&anonymous), names(&user));
        let mut all: Vec<&str> = a.iter().chain(&u).copied().collect();
        all.sort_unstable();
        all.dedup();
        let mut out = Vec::new();
        for name in all {
            if !name.contains('.') {
                out.push(format!(
                    "the request's local `{name}`: a setting of the application's has a dot \
                     (`app.{name}`); PostgreSQL's own are not set here"
                ));
            }
            if a.contains(&name) != u.contains(&name) {
                out.push(format!(
                    "the request's local `{name}` is set for a signed-in user and not for an \
                     anonymous request, or back: set it for both (`None` for nobody), or a \
                     transaction after another on one connection keeps its value"
                ));
            }
        }
        out
    }
}
