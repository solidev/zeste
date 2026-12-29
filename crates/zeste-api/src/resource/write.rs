//! The writes of the pipeline: [`Writes`], a resource that writes (its
//! input, its hooks), a creation ([`create`]) and a deletion
//! ([`destroy`], answered by a [`DeleteAnswer`]: nothing, or what the
//! deletion did); a database's refusal as a 400 or a 409
//! ([`write_error`]); an object still in the mode's scope once written
//! ([`written`]).

use serde_json::Value;
use zeste_db::Constraint;
use zeste_query::{Delete, Insert, KeyOf, Model, Prefix, Update};

use super::read::{check_parameters, field_set, object};
use super::{Resource, answers, authorize, base_query, insert_from, serialize};
use crate::auth::Ctx;
use crate::error::ApiError;
use crate::openapi::Components;
use crate::operations::Operations;
use crate::params::QueryParams;

/// A write refused by a database constraint is the client's mistake.
pub fn write_error(e: zeste_db::Error) -> ApiError {
    if let zeste_db::Error::Referenced { .. } = e {
        return ApiError::referenced(&e);
    }
    use crate::Msg;
    let message = match e.constraint() {
        Some((Constraint::Unique, name)) => Msg::UniqueViolated {
            name: name.to_owned(),
        },
        Some((Constraint::ForeignKey, name)) => Msg::ForeignKeyViolated {
            name: name.to_owned(),
        },
        Some((Constraint::NotNull, name)) => Msg::NotNullViolated {
            name: name.to_owned(),
        },
        Some((Constraint::Check, name)) => Msg::CheckViolated {
            name: name.to_owned(),
        },
        None => return ApiError::Database(e),
    };
    ApiError::BadRequest(message.into())
}

/// The object `id` as the mode sees it after a write, inside the write's
/// transaction. A write that takes the object out of the mode's scope is
/// refused: what a request creates or changes, it must still be allowed to
/// see.
pub(super) async fn written<R: Resource>(
    ctx: &Ctx,
    mode: R::Mode,
    id: KeyOf<R::Model>,
) -> Result<R::Model, ApiError> {
    let pk = Prefix::root::<R::Model>().col::<KeyOf<R::Model>>(R::Model::PK);
    ctx.db
        .first(&base_query::<R>(ctx, mode).filter(pk.eq(id)))
        .await?
        .ok_or(ApiError::Forbidden)
}

/// What a resource does around its writes. Every function has a default,
/// and the `Resource` derive implements the trait as it is unless the
/// resource is declared with `hooks`: the application then writes
/// `impl Writes for …` itself.
///
/// Every hook runs inside the transaction of the write, with `ctx.db` in
/// it: what a hook changes is kept or dropped with the write.
pub trait Writes: Resource {
    /// Before the insert: the checks that need the database, and the
    /// columns a creation sets by itself.
    fn creating(
        _ctx: &Ctx,
        _input: &Self::In,
        insert: Insert<Self::Model>,
    ) -> impl Future<Output = Result<Insert<Self::Model>, ApiError>> + Send {
        async move { Ok(insert) }
    }

    /// Before the update of `current`. `partial` is false for a PUT.
    fn updating(
        _ctx: &Ctx,
        _current: &Self::Model,
        _input: &Self::In,
        _partial: bool,
        update: Update<Self::Model>,
    ) -> impl Future<Output = Result<Update<Self::Model>, ApiError>> + Send {
        async move { Ok(update) }
    }

    /// After the insert or the update of the object `id`: what a write
    /// changes outside the object's own row.
    fn saved(
        _ctx: &Ctx,
        _id: KeyOf<Self::Model>,
        _input: &Self::In,
        _created: bool,
    ) -> impl Future<Output = Result<(), ApiError>> + Send {
        async { Ok(()) }
    }

    /// The parameters the written object is answered with: by default the
    /// request's own, so `fields` applies to writes as it does to reads.
    fn answer_params(params: &QueryParams, _created: bool) -> QueryParams {
        params.clone()
    }

    /// Deletes the object `id`. By default one `DELETE`, answered 204.
    /// What it reads from the query string is typed: zeste's
    /// [`safe_delete`](crate::delete::safe_delete) reads
    /// [`SafeDelete`](crate::delete::SafeDelete). What it answers is the
    /// resource's [`Resource::Deletion`]: a resource that answers a body
    /// writes this hook (the default answers nothing, and a resource that
    /// says it answers something does not build without it).
    fn deleting(
        ctx: &Ctx,
        id: KeyOf<Self::Model>,
    ) -> impl Future<Output = Result<Deleted<Self::Deletion>, ApiError>> + Send {
        async move {
            const {
                assert!(
                    <Self::Deletion as DeleteAnswer>::NO_CONTENT,
                    "a resource whose deletion answers a body (`delete(answer = ..)`) writes \
                     `Writes::deleting`, which gives it"
                )
            };
            let pk = Prefix::root::<Self::Model>().col::<KeyOf<Self::Model>>(Self::Model::PK);
            ctx.db
                .delete(&Delete::<Self::Model>::new().filter(pk.eq(id)))
                .await
                .map_err(|e| write_error(e.on_delete(Self::Model::TABLE)))?;
            // Only `NoContent` reaches here (the assertion above).
            let body = <Self::Deletion as DeleteAnswer>::nothing().ok_or_else(|| {
                ApiError::Internal("a deletion's answer without its hook".to_owned())
            })?;
            Ok(Deleted {
                body,
                simulated: false,
            })
        }
    }
}

/// What a deletion answers.
#[derive(Debug, Default)]
pub struct Deleted<B = NoContent> {
    /// What it answers: [`NoContent`], an empty 204, or a body, a 200.
    pub body: B,
    /// The deletion was only tried: its transaction is rolled back.
    pub simulated: bool,
}

/// A deletion that answers nothing: a 204.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NoContent;

/// What a deletion may answer: [`NoContent`], or a type that serializes
/// and describes itself, a 200 with its schema in the OpenAPI document.
#[diagnostic::on_unimplemented(
    message = "a deletion cannot answer `{Self}`: it has no JSON schema",
    label = "the OpenAPI document describes what a deletion answers",
    note = "derive it: `#[derive(serde::Serialize, zeste::JsonSchema)]`; zeste's \
            `safe_delete` answers `zeste::api::delete::Consequences`"
)]
pub trait DeleteAnswer: Send + 'static {
    /// An empty answer, a 204.
    const NO_CONTENT: bool = false;

    /// The answer's JSON, `None` for a 204.
    fn into_body(self) -> Result<Option<Value>, ApiError>;

    /// Its schema, `None` for a 204.
    fn schema(components: &mut Components) -> Option<Value>;

    /// The empty answer: [`NoContent`]'s, none for another.
    #[doc(hidden)]
    fn nothing() -> Option<Self>
    where
        Self: Sized;
}

impl DeleteAnswer for NoContent {
    const NO_CONTENT: bool = true;

    fn into_body(self) -> Result<Option<Value>, ApiError> {
        Ok(None)
    }

    fn schema(_: &mut Components) -> Option<Value> {
        None
    }

    fn nothing() -> Option<Self> {
        Some(NoContent)
    }
}

impl<T: serde::Serialize + crate::openapi::JsonSchema + Send + 'static> DeleteAnswer for T {
    fn into_body(self) -> Result<Option<Value>, ApiError> {
        serde_json::to_value(self)
            .map(Some)
            .map_err(|e| ApiError::Internal(e.to_string()))
    }

    fn schema(components: &mut Components) -> Option<Value> {
        Some(T::schema(components))
    }

    fn nothing() -> Option<Self> {
        None
    }
}

/// `POST /<path>`.
pub async fn create<R: Writes>(
    ctx: &Ctx,
    params: &QueryParams,
    body: &Value,
) -> Result<R::Out, ApiError> {
    let ctx = &ctx.with_params(params).with_action("create");
    let mode = authorize::<R>(ctx, "create")?;
    answers::<R>(Operations::CREATE)?;
    check_parameters::<R>(ctx, params, "create")?;
    let answer = R::answer_params(params, true);
    let fields = field_set::<R>(ctx, mode, &answer)?;

    let tx = ctx.db.begin().await?;
    let ctx = Ctx {
        db: tx.db().clone(),
        ..ctx.clone()
    };
    let id = insert_from::<R>(&ctx, body).await?;
    let row = written::<R>(&ctx, mode, id).await?;
    let mut out = serialize::<R::Out>(&ctx.with_params(&answer), vec![row], &fields).await?;
    tx.commit().await.map_err(write_error)?;
    Ok(out.remove(0))
}

/// `DELETE /<path>/{id}`: `None` is an empty 204, a body a 200.
pub async fn destroy<R: Writes>(
    ctx: &Ctx,
    id: &str,
    params: &QueryParams,
) -> Result<Option<Value>, ApiError> {
    let ctx = &ctx.with_params(params).with_action("destroy");
    let mode = authorize::<R>(ctx, "destroy")?;
    answers::<R>(Operations::DESTROY)?;
    check_parameters::<R>(ctx, params, "destroy")?;
    let tx = ctx.db.begin().await?;
    let ctx = Ctx {
        db: tx.db().clone(),
        ..ctx.clone()
    };
    let current = object::<R>(&ctx, mode, id).await?;
    let id = zeste_query::Keyed::key(&current);
    // The model's hooks run before the deletion, the row still there. (A
    // simulated deletion rolls them back with it.)
    <R::Model as zeste_db::hooks::ModelHooks>::deleting(&ctx.db, &current)
        .await
        .map_err(write_error)?;
    let deleted = R::deleting(&ctx, id).await?;
    if deleted.simulated {
        tx.rollback().await?;
    } else {
        tx.commit().await.map_err(write_error)?;
    }
    deleted.body.into_body()
}

/// Reads an optional JSON body: empty is `Null`, anything else must parse.
pub fn json_body(bytes: &[u8]) -> Result<Value, ApiError> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    serde_json::from_slice(bytes).map_err(|e| ApiError::BadRequest(invalid_json(&e).into()))
}

/// zeste's message for a body that is not JSON: its place and its category
/// (serde's English sentence is not sent).
pub fn invalid_json(error: &serde_json::Error) -> crate::Msg {
    use crate::Msg;
    use serde_json::error::Category;
    let problem = match error.classify() {
        Category::Syntax => Msg::JsonSyntax,
        Category::Eof => Msg::JsonEof,
        Category::Data => Msg::JsonData,
        Category::Io => Msg::JsonIo,
    };
    let (line, column) = (error.line(), error.column());
    Msg::InvalidJson {
        line,
        column,
        problem: Box::new(problem.into()),
    }
}
