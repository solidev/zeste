//! What the actions of a gallery (`gallery.rs`) and a logo (`logo.rs`)
//! share: the object answered as the request's mode reads it (`owner`), an
//! image read and answered, an image let go of (`forget`), the body for
//! the images' input, the [`Action`](zeste::api::Action) and the schemas
//! of the documentation.

use serde_json::Value;

use zeste::api::resource::{serialize, serialize_one, write_error};
use zeste::api::{Action, ApiError, Ctx, FieldSet, Method, Resource, Serializer, Writes};
use zeste::db::FromColumn;
use zeste::query::{Key, KeyOf, Keyed, Model, Prefix, Query};

/// The key of a resource's model: the object's, or an image's.
pub(super) type KeyIn<R> = KeyOf<<R as Resource>::Model>;

/// An image one object let go of: deleted when nothing else uses it (a
/// gallery's link, a logo's key), kept otherwise.
pub(super) async fn forget<I: Writes<Model: Keyed<Key: FromColumn>>>(
    ctx: &Ctx,
    image: KeyIn<I>,
) -> Result<(), ApiError> {
    let table = <I::Model as Model>::TABLE;
    if !zeste::api::delete::used(&ctx.db, ctx.tables(), table, image.clone())
        .await
        .map_err(write_error)?
    {
        <I as Writes>::deleting(ctx, image).await?;
    }
    Ok(())
}

/// The Django application's answer when the image is not there.
pub(super) fn not_found() -> ApiError {
    ApiError::Response(404, serde_json::json!({ "detail": "Image not found" }))
}

/// A table's or a column's name as SQL quotes it (its quotes dropped).
pub(super) fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', ""))
}

/// A key sent in a body or a form: as JSON (a number, a UUID's text), or
/// as text (a form's `"12"`).
pub(super) fn sent_id<K: Key>(value: Option<&Value>) -> Option<K> {
    let value = value?;
    K::from_json(value).or_else(|| value.as_str().and_then(|s| K::parse(s.trim())))
}

/// The body for the images' input: without what names the image.
pub(super) fn image_body(body: &Value) -> Value {
    match body {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .filter(|(k, _)| !matches!(k.as_str(), "id" | "pk" | "field"))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// What a resource's output writes, as a JSON value: the bytes the
/// request's serializer writes, read back.
pub(super) async fn as_json(
    ctx: &Ctx,
    value: impl zeste::api::serde::Serialize + Send,
) -> Result<Value, ApiError> {
    let bytes = zeste::api::files::serialize(ctx, value).await?;
    serde_json::from_slice(&bytes).map_err(|e| ApiError::Internal(e.to_string()))
}

/// The object, as the request's mode reads it.
pub(super) async fn owner<R: Resource<Model: Keyed<Key: FromColumn>>>(
    ctx: &Ctx,
    mode: R::Mode,
    id: KeyIn<R>,
    params: &zeste::api::QueryParams,
) -> Result<Value, ApiError> {
    let pk = Prefix::root::<R::Model>().col::<KeyIn<R>>(<R::Model as Model>::PK);
    let row = ctx
        .db
        .first(&zeste::api::resource::base_query::<R>(ctx, mode).filter(pk.eq(id)))
        .await?
        .ok_or(ApiError::NotFound)?;
    as_json(ctx, serialize_one::<R>(ctx, mode, row, params).await?).await
}

/// An image, as its resource's output writes it with its default fields.
pub(super) async fn image_out<I: Resource<Model: Keyed<Key: FromColumn>>>(
    ctx: &Ctx,
    id: KeyIn<I>,
) -> Result<Value, ApiError> {
    let row = image_row::<I>(ctx, id).await?;
    let fields = FieldSet::defaults(<I::Out as Serializer>::FIELDS);
    let out = serialize::<I::Out>(ctx, vec![row], &fields).await?;
    as_json(ctx, out.into_iter().next()).await
}

/// The image `id`, a row of the images' model; "Image not found" when
/// there is none.
pub(super) async fn image_row<I: Resource<Model: Keyed<Key: FromColumn>>>(
    ctx: &Ctx,
    id: KeyIn<I>,
) -> Result<I::Model, ApiError> {
    let pk = Prefix::root::<I::Model>().col::<KeyIn<I>>(<I::Model as Model>::PK);
    ctx.db
        .first(&Query::<I::Model>::all().filter(pk.eq(id)))
        .await?
        .ok_or_else(not_found)
}

/// An action on one object, at the path of its name, answered 200, its
/// body required when it has one: what every gallery and logo action is.
pub(super) fn action<R: Resource<Model: Keyed<Key: FromColumn>>>(
    name: &'static str,
    method: Method,
    run: zeste::api::resource::ActionFn<R>,
    description: &'static str,
    body: Option<fn(&mut zeste::api::openapi::Components) -> Value>,
    answer: fn(&mut zeste::api::openapi::Components) -> Value,
) -> Action<R> {
    Action {
        name,
        detail: true,
        method,
        path: name,
        run,
        parameters: Vec::new,
        segments: |_| Ok(()),
        path_parameters: Vec::new,
        body: body.map(|schema| zeste::api::ActionBody {
            schema,
            required: true,
        }),
        description,
        cached: false,
        reads: &[],
        status: 200,
        throttle: None,
        touches: None,
        transfer: Default::default(),
        answers: &[],
        answer,
    }
}

/// The schema of what most actions answer: the object, as the resource's
/// output writes it.
pub(super) fn object_schema<R: Resource>(
    components: &mut zeste::api::openapi::Components,
) -> Value {
    <R::Out as Serializer>::schema(components)
}

/// The body of an image's creation: the images' input.
pub(super) fn new_image_schema<I: Resource>(
    components: &mut zeste::api::openapi::Components,
) -> Value {
    <I::In as zeste::api::Input>::schema(components)
}

/// The body of an image's change: the image's key, and what changes.
pub(super) fn changed_image_schema<I: Resource>(
    components: &mut zeste::api::openapi::Components,
) -> Value {
    let input = <I::In as zeste::api::Input>::schema(components);
    let mut key = <KeyIn<I> as Key>::schema();
    key["description"] = "The image's key (or `pk`).".into();
    serde_json::json!({ "allOf": [
        {
            "type": "object",
            "properties": {
                "id": key
            },
            "required": ["id"]
        },
        input
    ] })
}

/// The body that names an image of the gallery.
pub(super) fn image_key_schema<I: Resource>(_: &mut zeste::api::openapi::Components) -> Value {
    let mut key = <KeyIn<I> as Key>::schema();
    key["description"] = "The image's key (or `id`).".into();
    serde_json::json!({
        "type": "object",
        "properties": {
            "pk": key
        },
        "required": ["pk"]
    })
}

/// The schema of an image, as its resource's output writes it.
pub(super) fn image_schema<I: Resource>(components: &mut zeste::api::openapi::Components) -> Value {
    <I::Out as Serializer>::schema(components)
}
