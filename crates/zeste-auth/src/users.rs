//! The user model `U`, read and written for the plugin: a user by their
//! sign-in name ([`user_by_login`], without case) or their key, a password
//! stored ([`Passwords`], the service an application
//! sets one with), a name or an address taken, and what a reset token is
//! made of (`state`, Django's clock).

use zeste::api::ApiError;
use zeste::prelude::*;
use zeste::query::{KeyFor, KeyOf, UserKeyed};

use super::tokens::State;
use super::{AuthUser, Passwords, blacklist, commands, password, tokens};
use jiff::Timestamp;

/// The user signing in as `login`: looked up without case in the first of
/// [`AuthUser::LOGIN`], in all of them for a name with an `@`. None when
/// two accounts match.
pub(super) async fn user_by_login<U: AuthUser>(
    db: &Db,
    login: &str,
) -> Result<Option<U>, ApiError> {
    let login = login.trim();
    if login.is_empty() {
        return Ok(None);
    }
    let escaped = escape_like(login);
    let columns: &[&str] = match login.contains('@') {
        true => U::LOGIN,
        false => &U::LOGIN[..1.min(U::LOGIN.len())],
    };
    let root = Prefix::root::<U>();
    let Some(cond) = columns
        .iter()
        .map(|c| root.col::<String>(c).ilike(escaped.clone()))
        .reduce(|a, b| a | b)
    else {
        return Ok(None);
    };
    // Two accounts with the same name but for case: none is taken.
    let found = db.all(&Query::<U>::all().filter(cond).limit(2)).await?;
    Ok(match found.len() {
        1 => found.into_iter().next(),
        _ => None,
    })
}

/// `text` matched as it is by `LIKE`: its `\\`, `%` and `_` escaped.
pub(super) fn escape_like(text: &str) -> String {
    text.chars()
        .flat_map(|c| match c {
            '\\' | '%' | '_' => vec!['\\', c],
            c => vec![c],
        })
        .collect()
}

/// The user of the key `id`.
pub(super) async fn user_by_id<U: AuthUser>(
    db: &Db,
    id: zeste::query::UserKey,
) -> Result<Option<U>, ApiError> {
    let pk = Prefix::root::<U>().col::<zeste::query::UserKey>(U::PK);
    Ok(db.first(&Query::<U>::all().filter(pk.eq(id))).await?)
}

/// Whether the address of the user `id` is confirmed; `true` for a model
/// that does not say ([`AuthUser::CONFIRMED`]).
pub(super) async fn is_confirmed<U: AuthUser>(
    db: &Db,
    id: zeste::query::UserKey,
) -> Result<bool, ApiError> {
    let Some(column) = U::CONFIRMED else {
        return Ok(true);
    };
    let root = Prefix::root::<U>();
    let confirmed = Query::<U>::all()
        .filter(root.col::<zeste::query::UserKey>(U::PK).eq(id))
        .filter(root.col::<bool>(column).eq(true));
    Ok(db.first(&confirmed).await?.is_some())
}

/// The update that says the address of the user `id` is confirmed, to
/// which more may be added; `None` for a model that does not say.
pub(super) fn confirming<U: AuthUser>(id: zeste::query::UserKey) -> Option<Update<U>> {
    let root = Prefix::root::<U>();
    let update = Update::<U>::new().set(root.col::<bool>(U::CONFIRMED?), true);
    Some(update.filter(root.col::<zeste::query::UserKey>(U::PK).eq(id)))
}

impl<U: AuthUser> Passwords<U> {
    /// Sets a user's password, hashed in Django's format: refused when it
    /// is shorter than the plugin's minimum, as a reset is. `user` is the
    /// user's key (`user.id`), or the raw key it holds (`1`).
    ///
    /// The user's other sign-ins end, as after any change of password
    /// ([`Passwords::sign_out`]): give `db` a transaction to write both
    /// or neither.
    pub async fn set(
        &self,
        db: &Db,
        user: impl KeyFor<KeyOf<U>>,
        password: &str,
    ) -> Result<(), ApiError> {
        let user = user.into_key().user_key();
        if let Some(why) = commands::too_short(self.min_length, password) {
            // The plugin's own routes read `password`: no input names it.
            return Err(ApiError::field_unchecked("password", why));
        }
        store_password::<U>(db, user, password, &self.hashers).await?;
        self.sign_out_key(db, user).await.map(|_| ())
    }

    /// Ends every sign-in of the user: each refresh token issued before
    /// now is refused (`POST /auth/logout/all`, from code: an account
    /// disabled, a device lost). Gives the time of the mark.
    ///
    /// An access token already given still serves until it expires (5
    /// minutes by default), as simplejwt's do; an account made inactive
    /// is refused at once, at its next request.
    pub async fn sign_out(
        &self,
        db: &Db,
        user: impl KeyFor<KeyOf<U>>,
    ) -> Result<Timestamp, ApiError> {
        self.sign_out_key(db, user.into_key().user_key()).await
    }

    /// The mark of the user whose key is `user`.
    async fn sign_out_key(
        &self,
        db: &Db,
        user: zeste::query::UserKey,
    ) -> Result<Timestamp, ApiError> {
        blacklist::everywhere(db, user, self.refresh).await
    }
}

/// The plugin's [`Passwords`] of the application `app`: an error when the
/// application has no `Auth<U>`.
pub fn passwords<U: AuthUser>(app: &zeste::Application) -> Result<Passwords<U>, String> {
    app.services()
        .get::<Passwords<U>>()
        .cloned()
        .ok_or_else(|| {
            "the application has no zeste_auth::Auth plugin for this user model".to_owned()
        })
}

/// Writes a user's password, hashed by `hashers`' writer: the plugin's own,
/// for a hash made again.
pub(super) async fn store_password<U: AuthUser>(
    db: &Db,
    user: zeste::query::UserKey,
    password: &str,
    hashers: &password::Hashers,
) -> Result<(), ApiError> {
    let root = Prefix::root::<U>();
    let hash = hashers.hash(password).map_err(ApiError::Internal)?;
    db.execute(
        &Update::<U>::new()
            .set(root.col::<String>(U::PASSWORD), hash)
            .filter(root.col::<zeste::query::UserKey>(U::PK).eq(user)),
    )
    .await
    .map_err(zeste::api::resource::write_error)?;
    Ok(())
}

/// Does another user than `except` have `value` in `column`, but for case
/// (as a sign-in reads it)?
pub(super) async fn taken<U: AuthUser>(
    db: &Db,
    column: Option<&'static str>,
    value: &str,
    except: Option<zeste::query::UserKey>,
) -> Result<bool, ApiError> {
    let Some(column) = column else {
        return Ok(false);
    };
    let root = Prefix::root::<U>();
    let mut query = Query::<U>::all()
        .filter(root.col::<String>(column).ilike(escape_like(value.trim())))
        .limit(1);
    if let Some(except) = except {
        query = query.filter(!root.col::<zeste::query::UserKey>(U::PK).eq(except));
    }
    Ok(db.first(&query).await?.is_some())
}

/// What a reset token of `user` is made of.
pub(super) fn state<U: AuthUser>(user: &U) -> State<'_> {
    State {
        id: user.key().user_key(),
        password: user.password_hash(),
        last_login: user.last_login(),
        email: user.email().unwrap_or(""),
    }
}

/// The seconds since 2001 by the clock Django's tokens are read with: the
/// process's local time.
pub(super) fn django_now() -> i64 {
    tokens::seconds(jiff::ZonedDateTime::now().datetime())
}
