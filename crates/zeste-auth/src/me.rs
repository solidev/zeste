//! `GET` and `PATCH {prefix}/me`: who the signed-in user is, and their own
//! fields, by the application's serializer and input of its user model
//! ([`Auth::me`](crate::Auth::me)).

use std::sync::Arc;

use serde_json::Value;
use zeste::api::input::Input;
use zeste::api::openapi::Components;
use zeste::api::resource::{Serializer, json_body, serialize_asked, update_input_with};
use zeste::api::{ApiError, BoxFuture, Ctx};
use zeste::prelude::*;
use zeste::query::{KeyOf, Keyed, ModelWrites, UserKeyed};

use crate::AuthUser;
use crate::users::user_by_id;

/// The plugin's user model `U` itself: what the model of `.me::<Out,
/// In>()`'s serializer and input must be.
#[diagnostic::on_unimplemented(
    message = "`.me::<Out, In>()` takes a serializer and an input of the user model `{U}`, and this one's model is `{Self}`",
    label = "a serializer or an input of `{Self}`, not of `{U}`"
)]
pub trait IsUserModel<U> {
    #[doc(hidden)]
    fn from_user(user: U) -> Self;
    #[doc(hidden)]
    fn of_user(user: &U) -> &Self;
}

impl<T> IsUserModel<T> for T {
    fn from_user(user: T) -> T {
        user
    }
    fn of_user(user: &T) -> &T {
        user
    }
}

/// Reads the user as the serializer answers them.
type Read = Arc<
    dyn Fn(Ctx, zeste::query::UserKey) -> BoxFuture<'static, Result<Value, ApiError>> + Send + Sync,
>;
/// The change, its answer and, with email verification, the new address
/// kept aside and the token that confirms it.
type Write = Arc<
    dyn Fn(
            Ctx,
            zeste::query::UserKey,
            Vec<u8>,
            Option<Verify>,
        ) -> BoxFuture<'static, Result<Changed, ApiError>>
        + Send
        + Sync,
>;
/// Writes a confirmed address.
type SetEmail = Arc<
    dyn Fn(Ctx, zeste::query::UserKey, String) -> BoxFuture<'static, Result<(), ApiError>>
        + Send
        + Sync,
>;
/// The serializer's schema and the input's.
type Schemas = fn(&mut Components) -> (Value, Value);

/// Email verification on: how long the token is valid (seconds).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Verify {
    pub ttl: i64,
}

/// What `PATCH /me` did.
pub(crate) struct Changed {
    /// The user as the serializer answers them.
    pub answer: Value,
    /// The new address kept aside and its token, to mail.
    pub pending: Option<(String, String)>,
}

/// The application's serializer and input, typed away.
pub(crate) struct Me {
    pub read: Read,
    pub write: Write,
    /// Writes a confirmed address, with the model's behaviours and hooks.
    pub set_email: SetEmail,
    /// The answer's schema and the body's.
    pub schemas: Schemas,
    /// The input writes the user's address.
    pub writes_email: bool,
}

impl Me {
    /// The serializer `S` and the input `I` of `.me::<S, I>()`, typed away
    /// for the routes.
    pub(crate) fn of<U, S, I>() -> Me
    where
        U: AuthUser,
        S: Serializer<Model: IsUserModel<U>> + 'static,
        I: Input<
                Model: IsUserModel<U>
                           + Keyed<Key: UserKeyed>
                           + FromRow
                           + ModelWrites
                           + zeste::db::hooks::ModelHooks
                           + Send
                           + Sync,
            > + 'static,
    {
        Me {
            read: Arc::new(|ctx, id| Box::pin(async move { read::<U, S>(&ctx, id).await })),
            write: Arc::new(|ctx, id, body, verify| {
                Box::pin(async move { write::<U, S, I>(ctx, id, body, verify).await })
            }),
            set_email: Arc::new(|ctx, id, email| {
                Box::pin(async move { set_email::<U, I>(ctx, id, email).await })
            }),
            schemas: |components| (S::schema(components), I::schema(components)),
            writes_email: I::COLUMNS.iter().any(|(_, c)| Some(*c) == U::EMAIL),
        }
    }
}

/// `PATCH /me`: the user `id`'s own row changed by the input `I`, in a
/// transaction, answered by `S`. With email verification (`verify`), a new
/// address is not written: it is kept aside, with the token that confirms
/// it, to mail.
async fn write<U, S, I>(
    ctx: Ctx,
    id: zeste::query::UserKey,
    body: Vec<u8>,
    verify: Option<Verify>,
) -> Result<Changed, ApiError>
where
    U: AuthUser,
    S: Serializer<Model: IsUserModel<U>> + 'static,
    I: Input<
            Model: IsUserModel<U>
                       + Keyed<Key: UserKeyed>
                       + FromRow
                       + ModelWrites
                       + zeste::db::hooks::ModelHooks
                       + Send
                       + Sync,
        > + 'static,
{
    let tx = ctx.db.begin().await?;
    let ctx = ctx.with_db(tx.db().clone());
    let body = json_body(&body)?;
    let current = user_by_id::<U>(&ctx.db, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let key = <KeyOf<I::Model> as UserKeyed>::from_user_key(id).ok_or(ApiError::NotFound)?;
    let now = current.email().unwrap_or("").to_owned();
    let mut new = None;
    update_input_with::<I>(
        &ctx,
        I::Model::of_user(&current),
        key,
        &body,
        true,
        |update| match verify {
            Some(_) => held_aside::<U, I::Model>(update, &now, &mut new),
            None => update,
        },
    )
    .await?;
    let pending = match (new, verify) {
        (Some(email), Some(verify)) => Some(keep_aside::<U>(&ctx.db, id, email, verify).await?),
        _ => None,
    };
    let answer = read::<U, S>(&ctx, id).await?;
    tx.commit()
        .await
        .map_err(zeste::api::resource::write_error)?;
    Ok(Changed { answer, pending })
}

/// The update without the new address, put in `new`: a new address waits
/// for its confirmation; the same one but for case (`now`), or none, is
/// written.
fn held_aside<U: AuthUser, M: Model>(
    update: Update<M>,
    now: &str,
    new: &mut Option<String>,
) -> Update<M> {
    let Some(column) = U::EMAIL else {
        return update;
    };
    match update.literal(column) {
        Some(SqlValue::Text(sent))
            if !sent.trim().is_empty() && !sent.trim().eq_ignore_ascii_case(now) =>
        {
            *new = Some(sent.trim().to_owned());
            update.without(column)
        }
        _ => update,
    }
}

/// Keeps the new address `email` aside (refused when another user has
/// it): the address and the token that confirms it, to mail.
async fn keep_aside<U: AuthUser>(
    db: &Db,
    id: zeste::query::UserKey,
    email: String,
    verify: Verify,
) -> Result<(String, String), ApiError> {
    if crate::users::taken::<U>(db, U::EMAIL, &email, Some(id)).await? {
        return Err(ApiError::field_unchecked(
            U::EMAIL.unwrap_or("email"),
            crate::messages::AuthMsg::EmailTaken,
        ));
    }
    let token = crate::email::pending(db, id, &email, verify.ttl).await?;
    Ok((email, token))
}

/// Writes the confirmed address `email` of the user `id`, with the model's
/// behaviours (`ModelWrites::updating`) and its hooks (`updated`).
async fn set_email<U, I>(ctx: Ctx, id: zeste::query::UserKey, email: String) -> Result<(), ApiError>
where
    U: AuthUser,
    I: Input<
            Model: IsUserModel<U>
                       + Keyed<Key: UserKeyed>
                       + FromRow
                       + ModelWrites
                       + zeste::db::hooks::ModelHooks
                       + Send
                       + Sync,
        > + 'static,
{
    let column = U::EMAIL
        .ok_or_else(|| ApiError::Internal("the user model has no email column".to_owned()))?;
    let current = user_by_id::<U>(&ctx.db, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let key = <KeyOf<I::Model> as UserKeyed>::from_user_key(id).ok_or(ApiError::NotFound)?;
    let root = Prefix::root::<I::Model>();
    let update = <I::Model as ModelWrites>::updating(
        Update::<I::Model>::new().set(root.col::<String>(column), email),
    );
    let pk = root.col::<KeyOf<I::Model>>(I::Model::PK);
    ctx.db
        .execute(&update.filter(pk.eq(key)))
        .await
        .map_err(zeste::api::resource::write_error)?;
    if <I::Model as zeste::db::hooks::ModelHooks>::ANY {
        let row = zeste::api::resource::whole_row::<I::Model>(&ctx, key).await?;
        <I::Model as zeste::db::hooks::ModelHooks>::updated(
            &ctx.db,
            Some(I::Model::of_user(&current)),
            &row,
        )
        .await
        .map_err(zeste::api::resource::write_error)?;
    }
    Ok(())
}

/// The user `id` as `S`, with the fields the request asks for.
async fn read<U, S>(ctx: &Ctx, id: zeste::query::UserKey) -> Result<Value, ApiError>
where
    U: AuthUser,
    S: Serializer<Model: IsUserModel<U>>,
{
    let user = user_by_id::<U>(&ctx.db, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let out = serialize_asked::<S>(ctx, vec![S::Model::from_user(user)]).await?;
    out.into_iter()
        .next()
        .map(|one| serde_json::to_value(one).map_err(|e| ApiError::Internal(e.to_string())))
        .ok_or(ApiError::NotFound)?
}
