//! Sign-up: `POST {prefix}/register` creates an account to confirm by the
//! application's input of its user model
//! ([`Auth::registration`](crate::Auth::registration)), and mails the
//! token that confirms it.

use std::sync::Arc;

use serde_json::{Value, json};
use zeste::api::input::Input;
use zeste::api::openapi::Components;
use zeste::api::resource::insert_input;
use zeste::api::{ApiError, BoxFuture, Ctx};
use zeste::prelude::*;
use zeste::query::{Keyed, ModelWrites, UserKeyed};

use crate::AuthUser;

/// The plugin's user model `U` itself: what the model of
/// `.registration::<In>()`'s input must be.
#[diagnostic::on_unimplemented(
    message = "`.registration::<In>()` takes an input of the user model `{U}`, and this one's model is `{Self}`",
    label = "an input of `{Self}`, not of `{U}`"
)]
pub trait RegistersUser<U> {}

impl<T> RegistersUser<T> for T {}

/// Creates the user from the body (the password and the flag to confirm
/// set by the plugin, the hash given): their key.
type Create = Arc<
    dyn Fn(Ctx, Value, String) -> BoxFuture<'static, Result<zeste::query::UserKey, ApiError>>
        + Send
        + Sync,
>;
/// Reads the body by the input, writing nothing: its errors.
type Check = Arc<dyn Fn(Ctx, Value) -> BoxFuture<'static, Result<(), ApiError>> + Send + Sync>;

/// The application's input, typed away.
pub(crate) struct Registration {
    pub create: Create,
    pub check: Check,
    /// The body's schema: the input's, and the password.
    pub schema: fn(&mut Components) -> Value,
}

impl Registration {
    /// The input `I` of `.registration::<I>()`, typed away for the route.
    pub(crate) fn of<U, I>() -> Registration
    where
        U: AuthUser,
        I: Input<
                Model: RegistersUser<U>
                           + Keyed<Key: UserKeyed>
                           + FromRow
                           + ModelWrites
                           + zeste::db::hooks::ModelHooks
                           + Send
                           + Sync,
            > + 'static,
    {
        Registration {
            create: Arc::new(|ctx, body, hash| {
                Box::pin(async move {
                    let root = Prefix::root::<I::Model>();
                    let id = insert_input::<I>(&ctx, &body, |insert| {
                        let insert = insert.value(root.col::<String>(U::PASSWORD), hash);
                        // To confirm; in `is_active` for a model that has
                        // no column for it.
                        match U::CONFIRMED.or(U::IS_ACTIVE) {
                            Some(column) => insert.value(root.col::<bool>(column), false),
                            None => insert,
                        }
                    })
                    .await?;
                    Ok(id.user_key())
                })
            }),
            check: Arc::new(|ctx, body| {
                Box::pin(async move {
                    zeste::api::input::read::<I>(&ctx, &body, false, None).await?;
                    Ok(())
                })
            }),
            schema: schema::<I>,
        }
    }
}

/// The body's schema: the input's, and the password.
fn schema<I: Input>(components: &mut Components) -> Value {
    let input = I::schema(components);
    json!({
        "allOf": [
            input,
            {
                "type": "object",
                "properties": {
                    "password": {
                        "type": "string",
                        "description": "The password: hashed, never stored as sent.",
                    },
                },
                "required": ["password"],
            },
        ],
    })
}
