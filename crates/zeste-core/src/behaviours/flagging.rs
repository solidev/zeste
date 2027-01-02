//! [`Flags`]: strings an object carries, their filter (`?flags=a,b`) and
//! their actions, `add_flag`, `remove_flag` (hand-written SQL that keeps
//! the order they were added in) and `get_flags` (the counts, kept by the
//! cache). `flagging/hidden.rs`: [`HiddenFlags`], the flags `get_flags`
//! leaves out.

mod hidden;

use std::marker::PhantomData;
use zeste_api::Msg;

use serde_json::Value;

pub use hidden::{AllFlags, HiddenFlags};

use crate::api::{Action, ActionInput, ApiError, Behaviour, BoxFuture, Ctx, Method, Resource};
use crate::query::{Model, Prefix, Query, Value as Sql};

/// Flags: strings an object carries, added and removed one by one.
///
/// `Flags` counts every flag in `get_flags`; `Flags<H>` leaves out those
/// [`HiddenFlags`] `H` names by their prefixes (a Django application's
/// `flags_exclude`), unless the request says `?full_flags`.
pub struct Flags<H: HiddenFlags = AllFlags>(PhantomData<fn() -> H>);

impl Flags {
    /// The flags a body sends, `flag` or `flags`, each of 1 to 30 characters.
    fn sent(body: &Value) -> Result<Vec<String>, ApiError> {
        let flags: Vec<String> = match (body.get("flag"), body.get("flags")) {
            (Some(Value::String(flag)), _) => vec![flag.clone()],
            (_, Some(Value::Array(flags))) => flags
                .iter()
                .map(|f| f.as_str().map(str::to_owned))
                .collect::<Option<_>>()
                .ok_or_else(|| ApiError::BadRequest(Msg::FlagsList.into()))?,
            _ => return Err(ApiError::BadRequest(Msg::FlagShape.into())),
        };
        if flags.iter().any(|f| f.is_empty() || f.chars().count() > 30) {
            return Err(ApiError::BadRequest(Msg::FlagLength.into()));
        }
        Ok(flags)
    }

    /// Adds or removes the flags sent, and answers the object's flags,
    /// `{"flags": [...]}`, as a real Django application's `add_flag` and
    /// `remove_flag` do.
    ///
    /// The flags keep the order they were added in (the Django application appends them):
    /// a new one goes at the end, once, and removing one leaves the others
    /// where they were. Removing a flag the object does not have is no
    /// error (the Django application's `list.remove` is a 500 there).
    async fn change<R: Resource>(
        ctx: &Ctx,
        input: ActionInput<R>,
        add: bool,
    ) -> Result<Value, ApiError> {
        // The object was read through the mode's query before the handler:
        // the request may see it.
        let id = input.id.ok_or(ApiError::NotFound)?;
        let flags = Self::sent(&input.body)?;
        let table = <R::Model as Model>::TABLE;
        let pk = <R::Model as Model>::PK;
        let set = match add {
            // Those sent that are not there yet, in the order sent, once each.
            true => {
                "\"flags\" || ARRAY(SELECT f FROM unnest(CAST($1 AS varchar[])) \
                 WITH ORDINALITY AS t(f, i) WHERE NOT f = ANY(\"flags\") \
                 GROUP BY f ORDER BY MIN(i))"
            }
            false => {
                "ARRAY(SELECT f FROM unnest(\"flags\") WITH ORDINALITY AS t(f, i) \
                 WHERE NOT f = ANY($1) ORDER BY i)"
            }
        };
        let rows: Vec<(Vec<String>,)> = ctx
            .db
            .query_sql(
                &format!(
                    "UPDATE \"{table}\" SET \"flags\" = {set} WHERE \"{pk}\" = $2 \
                     RETURNING \"flags\""
                ),
                &[Sql::TextArray(flags), crate::query::Key::value(&id)],
            )
            .await
            .map_err(crate::api::resource::write_error)?;
        // Hand-written SQL: the observers (a cache) are told what it changed.
        ctx.db.wrote(table);
        let (flags,) = rows.into_iter().next().ok_or(ApiError::NotFound)?;
        answer(Flagged { flags })
    }

    /// How many objects the request may see have each flag, as a real
    /// Django application's `get_flags` answers: `[{"flag": "a", "count": 12}, …]`, the most
    /// frequent first, then by name. That application counts the whole table, whoever
    /// asks; here a user counts only what they may see. The flags `H`
    /// hides are left out, unless the request says `?full_flags`.
    async fn count<R: Resource, H: HiddenFlags>(
        ctx: &Ctx,
        input: ActionInput<R>,
    ) -> Result<Value, ApiError> {
        let inner = crate::api::resource::base_query::<R>(ctx, input.mode)
            .as_select()
            .to_sql()?;
        let sql = format!(
            "SELECT f, COUNT(*) FROM ({}) AS q, unnest(q.\"flags\") AS f \
             GROUP BY f ORDER BY COUNT(*) DESC, f",
            inner.text
        );
        let counts: Vec<(String, i64)> = ctx.db.query_sql(&sql, &inner.params).await?;
        let shown = hidden::shown::<H>(&input.params);
        answer(
            counts
                .into_iter()
                .filter(|(flag, _)| shown(flag))
                .map(|(flag, count)| FlagCount { flag, count })
                .collect::<Vec<_>>(),
        )
    }
}

/// What `add_flag` and `remove_flag` answer.
#[derive(crate::api::serde::Serialize, crate::JsonSchema)]
#[serde(crate = "crate::api::serde")]
struct Flagged {
    /// The object's flags, in the order they were added.
    flags: Vec<String>,
}

/// A flag of `get_flags`' answer.
#[derive(crate::api::serde::Serialize, crate::JsonSchema)]
#[serde(crate = "crate::api::serde")]
struct FlagCount {
    flag: String,
    /// How many of the objects the request may see have it.
    count: i64,
}

fn flagged_schema(components: &mut crate::api::openapi::Components) -> Value {
    <Flagged as crate::api::openapi::JsonSchema>::schema(components)
}

/// What `add_flag` and `remove_flag` read: one flag, or several.
fn flags_sent_schema(components: &mut crate::api::openapi::Components) -> Value {
    let flag = serde_json::json!({ "type": "string", "minLength": 1, "maxLength": 30 });
    components.named("FlagsSent", |_| {
        serde_json::json!({
            "type": "object",
            "description": "One flag (`flag`), or several (`flags`).",
            "properties": {
                "flag": flag,
                "flags": { "type": "array", "items": flag }
            },
            "anyOf": [{ "required": ["flag"] }, { "required": ["flags"] }]
        })
    })
}

fn counts_schema(components: &mut crate::api::openapi::Components) -> Value {
    <Vec<FlagCount> as crate::api::openapi::JsonSchema>::schema(components)
}

/// An answer as JSON.
fn answer(value: impl crate::api::serde::Serialize) -> Result<Value, ApiError> {
    serde_json::to_value(value).map_err(|e| ApiError::Internal(e.to_string()))
}

fn add_flag<R: Resource>(
    ctx: &Ctx,
    input: ActionInput<R>,
) -> BoxFuture<'_, Result<Value, ApiError>> {
    Box::pin(<Flags>::change::<R>(ctx, input, true))
}

fn remove_flag<R: Resource>(
    ctx: &Ctx,
    input: ActionInput<R>,
) -> BoxFuture<'_, Result<Value, ApiError>> {
    Box::pin(<Flags>::change::<R>(ctx, input, false))
}

fn count_flags<R: Resource, H: HiddenFlags>(
    ctx: &Ctx,
    input: ActionInput<R>,
) -> BoxFuture<'_, Result<Value, ApiError>> {
    Box::pin(<Flags>::count::<R, H>(ctx, input))
}

/// What [`Flags`] reads on a list.
#[derive(Debug, Default, crate::Parameters)]
#[parameters(on(list))]
pub struct FlagsParams {
    /// Comma-separated: the objects that have every one of these flags
    /// (`flags=a,b`).
    pub flags: Option<Vec<String>>,
}

impl<R: Resource, H: HiddenFlags> Behaviour<R> for Flags<H> {
    /// `flags`, which the client writes (no `WRITES`): a generated input
    /// offers it.
    const COLUMNS: &'static [&'static str] = &["flags"];
    const ACTIONS: &'static [&'static str] = &["add_flag", "remove_flag", "get_flags"];
    type Parameters = FlagsParams;

    fn filter(query: Query<R::Model>, params: &FlagsParams) -> Query<R::Model> {
        let Some(flags) = params.flags.clone() else {
            return query;
        };
        match flags.is_empty() {
            true => query,
            false => query.filter(
                Prefix::root::<R::Model>()
                    .col::<Vec<String>>("flags")
                    .contains(flags),
            ),
        }
    }

    fn actions() -> Vec<Action<R>> {
        let action = |name, detail, method, run, description, answer| Action {
            name,
            detail,
            method,
            path: name,
            run,
            parameters: match method {
                Method::Get => hidden::parameters::<H>,
                _ => Vec::new,
            },
            segments: |_| Ok(()),
            path_parameters: Vec::new,
            body: (method == Method::Post).then_some(crate::api::ActionBody {
                schema: flags_sent_schema,
                required: true,
            }),
            description,
            // The counts: kept by the cache, stale on a write to the table
            // (`add_flag` says it wrote).
            cached: method == Method::Get,
            reads: &[],
            status: 200,
            throttle: None,
            touches: None,
            transfer: Default::default(),
            answers: &[],
            answer,
        };
        vec![
            action(
                "add_flag",
                true,
                Method::Post,
                add_flag::<R>,
                "Adds flags to the object.\n\nThe body is `{\"flag\": \"a\"}` or `{\"flags\": [\"a\", \"b\"]}`; the answer is the object's flags, `{\"flags\": [\"a\", \"b\"]}`, in the order they were added.",
                flagged_schema,
            ),
            action(
                "remove_flag",
                true,
                Method::Post,
                remove_flag::<R>,
                "Removes flags from the object.\n\nThe body is `{\"flag\": \"a\"}` or `{\"flags\": [\"a\", \"b\"]}`; a flag the object does not have is no error. The answer is the object's flags, `{\"flags\": [\"a\"]}`.",
                flagged_schema,
            ),
            action(
                "get_flags",
                false,
                Method::Get,
                count_flags::<R, H>,
                "How many of the objects the request may see have each flag.\n\n\
                 `[{\"flag\": \"a\", \"count\": 12}, …]`, the most frequent first.",
                counts_schema,
            ),
        ]
    }
}
