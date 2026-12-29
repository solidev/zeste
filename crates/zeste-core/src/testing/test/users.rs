//! The users of a test ([`Test::user`]): a [`UserBuilder`] sets the
//! flags, groups and password, then creates the [`User`] through the
//! plugin that creates users (`zeste_auth`'s `TestUsers`).

use std::future::{Future, IntoFuture};
use std::pin::Pin;

use zeste_api::{Identity, NewUser, TestUsers};

use super::Test;

impl Test {
    /// A user to create, in the application's user model (through the
    /// `zeste_auth` plugin): `t.user("alice").staff().groups(["drivers"]).await`.
    pub fn user(&self, username: &str) -> UserBuilder<'_> {
        UserBuilder {
            test: self,
            user: NewUser {
                username: username.to_owned(),
                is_active: true,
                ..NewUser::default()
            },
        }
    }
}

/// A user of a test, created in the application's user model.
#[derive(Debug, Clone)]
pub struct User {
    /// Their key in the user model: `user.id.key::<UserId>()` typed,
    /// `user.id.as_i64()` for an integer one.
    pub id: crate::query::UserKey,
    /// Their username, as given.
    pub username: String,
    /// Their password, when one was given.
    pub password: Option<String>,
    /// Who they are to a request: what
    /// [`Client::as_user`](crate::testing::Client::as_user) sends.
    pub identity: Identity,
}

/// [`Test::user`]: the user's flags, groups and password, then awaited.
#[must_use = "a user is created when awaited"]
pub struct UserBuilder<'t> {
    test: &'t Test,
    user: NewUser,
}

impl<'t> UserBuilder<'t> {
    /// `is_staff`.
    pub fn staff(mut self) -> Self {
        self.user.is_staff = true;
        self
    }

    /// `is_superuser`.
    pub fn superuser(mut self) -> Self {
        self.user.is_superuser = true;
        self
    }

    /// Created inactive (`is_active` false).
    pub fn inactive(mut self) -> Self {
        self.user.is_active = false;
        self
    }

    /// In these groups, by their slugs; they must exist.
    pub fn groups<S: Into<String>>(mut self, groups: impl IntoIterator<Item = S>) -> Self {
        self.user.groups.extend(groups.into_iter().map(Into::into));
        self
    }

    /// With a password, to sign in with
    /// ([`Client::sign_in`](crate::testing::Client::sign_in)).
    pub fn password(mut self, password: &str) -> Self {
        self.user.password = Some(password.to_owned());
        self
    }

    /// With an email address (none by default).
    pub fn email(mut self, email: &str) -> Self {
        self.user.email = Some(email.to_owned());
        self
    }

    /// Creates the user.
    #[track_caller]
    pub fn create(self) -> impl Future<Output = User> + 't {
        let caller = std::panic::Location::caller();
        let UserBuilder { test, user } = self;
        async move {
            let Some(users) = test.state.services.get::<TestUsers>() else {
                panic!(
                    "the application has no plugin that creates users (zeste_auth::Auth) \
                     ({caller}): sign requests in with client.as_identity(Identity {{ .. }})"
                );
            };
            let identity = users
                .0
                .create(&test.db, &user)
                .await
                .unwrap_or_else(|error| panic!("the user {} ({caller}): {error}", user.username));
            User {
                id: identity.id,
                username: user.username,
                password: user.password,
                identity,
            }
        }
    }
}

impl<'t> IntoFuture for UserBuilder<'t> {
    type Output = User;
    type IntoFuture = Pin<Box<dyn Future<Output = User> + 't>>;

    #[track_caller]
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.create())
    }
}
