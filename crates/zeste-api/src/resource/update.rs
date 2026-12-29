//! Updates and what a creation inserts: an input's columns into an
//! `INSERT` ([`insert_from`], [`insert_input`]) or an `UPDATE`
//! ([`update_from`], [`update_as`]), a PATCH's fields only, a PUT's
//! whole row ([`whole_row`]); [`update`], the step of the pipeline.

use serde_json::Value;
use zeste_db::FromRow;
use zeste_query::{Insert, Key, KeyOf, Keyed, Model, Prefix, Update};

use super::read::{check_parameters, field_set, object};
use super::write::written;
use super::{Writes, answers, authorize, serialize, write_error};
use crate::auth::Ctx;
use crate::error::ApiError;
use crate::input::{self, Input};
use crate::operations::Operations;
use crate::params::QueryParams;

/// What a creation of `R` writes, without its permission, its
/// transaction or its answer: `body` read as `R`'s input, its behaviours,
/// its hooks, the insert. Gives the new object's id.
///
/// For an action that creates an object of another resource, in its own
/// transaction (`ctx.db`): an image added to a gallery.
pub async fn insert_from<R: Writes>(ctx: &Ctx, body: &Value) -> Result<KeyOf<R::Model>, ApiError> {
    let input: R::In = input::read(ctx, body, false, None).await?;
    // The model's behaviours, then the resource's, then its hooks.
    let insert = <R::Model as zeste_query::ModelWrites>::inserting(input.insert());
    let insert = R::behaviours_creating(ctx, insert).await?;
    let insert = R::creating(ctx, &input, insert).await?;
    // On a nested route, the parent's key the URL gives.
    #[cfg(feature = "nested-routes")]
    let insert = match &ctx.within {
        Some(within) => within.set(insert),
        None => insert,
    };
    let written = ctx.db.insert(&insert).await.map_err(write_error)?;
    let id = written.key();
    // The model's hooks (`#[model(hooks(…))]`), on the row as written.
    if <R::Model as zeste_db::hooks::ModelHooks>::ANY {
        let row = whole_row::<R::Model>(ctx, id.clone()).await?;
        <R::Model as zeste_db::hooks::ModelHooks>::inserted(&ctx.db, &row)
            .await
            .map_err(write_error)?;
    }
    input::write_links(ctx, id.value(), input.links()).await?;
    R::saved(ctx, id.clone(), &input, true).await?;
    Ok(id)
}

/// The object `id` of `M`, every column, out of any mode's scope: what the
/// model's hooks are given.
pub async fn whole_row<M: Keyed + FromRow + Send + Sync>(
    ctx: &Ctx,
    id: KeyOf<M>,
) -> Result<M, ApiError> {
    let pk = Prefix::root::<M>().col::<KeyOf<M>>(M::PK);
    ctx.db
        .first(&zeste_query::Query::<M>::all().filter(pk.eq(id)))
        .await?
        .ok_or(ApiError::NotFound)
}

/// What a change of the object `id` of `R` (`current`) writes, as
/// [`insert_from`] for a creation.
pub async fn update_from<R: Writes>(
    ctx: &Ctx,
    current: &R::Model,
    id: KeyOf<R::Model>,
    body: &Value,
    partial: bool,
) -> Result<(), ApiError> {
    let input: R::In = input::read(ctx, body, partial, Some(id.value())).await?;
    let update = match input.update().is_empty() {
        // Nothing sent: nothing the model's behaviours add either.
        true => input.update(),
        false => <R::Model as zeste_query::ModelWrites>::updating(input.update()),
    };
    let update = R::behaviours_updating(ctx, current, update).await?;
    let update = R::updating(ctx, current, &input, partial, update).await?;
    if !update.is_empty() {
        let pk = Prefix::root::<R::Model>().col::<KeyOf<R::Model>>(R::Model::PK);
        ctx.db
            .execute(&update.filter(pk.eq(id.clone())))
            .await
            .map_err(write_error)?;
        // The model's hooks, given the row before (`current`) and after.
        if <R::Model as zeste_db::hooks::ModelHooks>::ANY {
            let row = whole_row::<R::Model>(ctx, id.clone()).await?;
            <R::Model as zeste_db::hooks::ModelHooks>::updated(&ctx.db, Some(current), &row)
                .await
                .map_err(write_error)?;
        }
    }
    input::write_links(ctx, id.value(), input.links()).await?;
    R::saved(ctx, id, &input, false).await?;
    Ok(())
}

/// A change of the object `id` of `R` read by another input than the
/// resource's, `I` (fewer fields: zeste's `update_image` reads the
/// gallery's `Changes`). The model's behaviours, the resource's (its
/// `Dimensions`) and the model's hooks run, as in [`update_from`]; the
/// resource's own `updating` and `saved` take its input, so they do not.
pub async fn update_as<R: Writes, I: input::Input<Model = R::Model>>(
    ctx: &Ctx,
    current: &R::Model,
    id: KeyOf<R::Model>,
    body: &Value,
) -> Result<(), ApiError> {
    let input: I = input::read(ctx, body, true, Some(id.value())).await?;
    let update = match input.update().is_empty() {
        true => input.update(),
        false => <R::Model as zeste_query::ModelWrites>::updating(input.update()),
    };
    let update = R::behaviours_updating(ctx, current, update).await?;
    if !update.is_empty() {
        let pk = Prefix::root::<R::Model>().col::<KeyOf<R::Model>>(R::Model::PK);
        ctx.db
            .execute(&update.filter(pk.eq(id.clone())))
            .await
            .map_err(write_error)?;
        if <R::Model as zeste_db::hooks::ModelHooks>::ANY {
            let row = whole_row::<R::Model>(ctx, id.clone()).await?;
            <R::Model as zeste_db::hooks::ModelHooks>::updated(&ctx.db, Some(current), &row)
                .await
                .map_err(write_error)?;
        }
    }
    input::write_links(ctx, id.value(), input.links()).await?;
    Ok(())
}

/// A change of the object `id` of `I`'s model (`current`) read by the
/// input `I` alone, outside any resource: its validation (the keys it
/// points to, what must be unique), the model's behaviours and hooks, its
/// links. In `ctx.db` (a transaction the caller opens). zeste-auth's
/// `PATCH /auth/me` writes a user's own row so.
pub async fn update_input<I: input::Input>(
    ctx: &Ctx,
    current: &I::Model,
    id: KeyOf<I::Model>,
    body: &Value,
    partial: bool,
) -> Result<(), ApiError>
where
    I::Model:
        Keyed + FromRow + zeste_query::ModelWrites + zeste_db::hooks::ModelHooks + Send + Sync,
{
    update_input_with::<I>(ctx, current, id, body, partial, |update| update).await
}

/// [`update_input`], the update the input makes changed by `adjust`
/// before the model's behaviours: a column taken out of it. zeste-auth's
/// email verification keeps a new address aside so.
pub async fn update_input_with<I: input::Input>(
    ctx: &Ctx,
    current: &I::Model,
    id: KeyOf<I::Model>,
    body: &Value,
    partial: bool,
    adjust: impl FnOnce(Update<I::Model>) -> Update<I::Model>,
) -> Result<(), ApiError>
where
    I::Model:
        Keyed + FromRow + zeste_query::ModelWrites + zeste_db::hooks::ModelHooks + Send + Sync,
{
    let input: I = input::read(ctx, body, partial, Some(id.value())).await?;
    let update = adjust(input.update());
    let update = match update.is_empty() {
        true => update,
        false => <I::Model as zeste_query::ModelWrites>::updating(update),
    };
    if !update.is_empty() {
        let pk = Prefix::root::<I::Model>().col::<KeyOf<I::Model>>(I::Model::PK);
        ctx.db
            .execute(&update.filter(pk.eq(id.clone())))
            .await
            .map_err(write_error)?;
        if <I::Model as zeste_db::hooks::ModelHooks>::ANY {
            let row = whole_row::<I::Model>(ctx, id.clone()).await?;
            <I::Model as zeste_db::hooks::ModelHooks>::updated(&ctx.db, Some(current), &row)
                .await
                .map_err(write_error)?;
        }
    }
    input::write_links(ctx, id.value(), input.links()).await?;
    Ok(())
}

/// A creation of an object of `I`'s model read by the input `I` alone,
/// outside any resource: its validation (the keys it points to, what must
/// be unique), the model's behaviours, `complete` (the columns the caller
/// sets itself, given last), the model's hooks, its links. In `ctx.db` (a
/// transaction the caller opens). Gives the new object's key. zeste-auth's
/// `POST /auth/register` creates a user so.
pub async fn insert_input<I: input::Input>(
    ctx: &Ctx,
    body: &Value,
    complete: impl FnOnce(Insert<I::Model>) -> Insert<I::Model>,
) -> Result<KeyOf<I::Model>, ApiError>
where
    I::Model:
        Keyed + FromRow + zeste_query::ModelWrites + zeste_db::hooks::ModelHooks + Send + Sync,
{
    let input: I = input::read(ctx, body, false, None).await?;
    let insert = complete(<I::Model as zeste_query::ModelWrites>::inserting(
        input.insert(),
    ));
    let written = ctx.db.insert(&insert).await.map_err(write_error)?;
    let id = written.key();
    if <I::Model as zeste_db::hooks::ModelHooks>::ANY {
        let row = whole_row::<I::Model>(ctx, id.clone()).await?;
        <I::Model as zeste_db::hooks::ModelHooks>::inserted(&ctx.db, &row)
            .await
            .map_err(write_error)?;
    }
    input::write_links(ctx, id.value(), input.links()).await?;
    Ok(id)
}

/// `PUT /<path>/{id}` (every required field) and, with `partial`,
/// `PATCH /<path>/{id}` (only what changes).
pub async fn update<R: Writes>(
    ctx: &Ctx,
    id: &str,
    params: &QueryParams,
    body: &Value,
    partial: bool,
) -> Result<R::Out, ApiError> {
    let action = if partial { "partial_update" } else { "update" };
    let ctx = &ctx.with_params(params).with_action(action);
    let operation = if partial {
        Operations::PARTIAL_UPDATE
    } else {
        Operations::UPDATE
    };
    let mode = authorize::<R>(ctx, action)?;
    answers::<R>(operation)?;
    check_parameters::<R>(ctx, params, action)?;
    let answer = R::answer_params(params, false);
    let fields = field_set::<R>(ctx, mode, &answer)?;

    let tx = ctx.db.begin().await?;
    let ctx = Ctx {
        db: tx.db().clone(),
        ..ctx.clone()
    };
    // The object must be in the mode's scope before the change…
    let current = object::<R>(&ctx, mode, id).await?;
    let id = zeste_query::Keyed::key(&current);
    update_from::<R>(&ctx, &current, id.clone(), body, partial).await?;
    // … and after it.
    let row = written::<R>(&ctx, mode, id).await?;
    let mut out = serialize::<R::Out>(&ctx.with_params(&answer), vec![row], &fields).await?;
    tx.commit().await.map_err(write_error)?;
    Ok(out.remove(0))
}
