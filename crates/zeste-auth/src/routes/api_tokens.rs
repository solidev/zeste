//! The routes of personal API tokens ([`Auth::api_tokens`](crate::Auth::api_tokens)):
//! a signed-in user's own, listed, made (shown once), revoked.

use crate::messages::AuthMsg;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use zeste::api::{Answer, ApiError, RouteCall};
use zeste::prelude::*;

use super::{body, internal};
use crate::api_tokens::{ApiTokenRow, mint};
use crate::{AuthUser, Routes};

/// A token as a list shows it: never the token itself.
fn shown(row: &ApiTokenRow) -> Value {
    json!({
        "id": row.id,
        "name": row.name,
        "prefix": row.prefix,
        "created": row.created,
        "expires": row.expires,
        "last_used": row.last_used,
        "read_only": row.read_only,
        "paths": row.paths,
    })
}

/// The scope sent with a new token: `read_only` (a boolean), `paths` (a
/// list of paths starting with `/`, at most 20); the field's error
/// otherwise.
fn scope_sent(sent: &serde_json::Map<String, Value>) -> Result<(bool, Vec<String>), Answer> {
    let read_only = match sent.get("read_only") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(read_only)) => *read_only,
        Some(_) => {
            let why = "true or false: whether the token may only read.";
            return Err(Answer::value(400, &json!({ "read_only": [why] })));
        }
    };
    let paths = match sent.get("paths") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(paths)) => paths
            .iter()
            .map(|p| p.as_str().filter(|p| p.starts_with('/') && p.len() <= 200))
            .collect::<Option<Vec<_>>>()
            .filter(|p| p.len() <= 20)
            .ok_or_else(|| Answer::value(400, &json!({ "paths": [AuthMsg::TokenPaths.now()] })))?
            .into_iter()
            .map(str::to_owned)
            .collect(),
        Some(_) => {
            let why = AuthMsg::TokenPathList.now();
            return Err(Answer::value(400, &json!({ "paths": [why] })));
        }
    };
    Ok((read_only, paths))
}

/// The longest life a token may be given, in days (ten years).
const MOST_DAYS: i64 = 3650;

impl<U: AuthUser> Routes<U> {
    /// `GET {prefix}/tokens`: the user's tokens, the newest first.
    pub(super) async fn token_list(&self, call: RouteCall) -> Answer {
        let (ctx, id) = match self.signed_in(&call).await {
            Ok(found) => found,
            Err(answer) => return answer,
        };
        let query = Query::<ApiTokenRow>::new()
            .filter(ApiTokenRow::user_id().eq(id))
            .order_by([ApiTokenRow::id().desc()]);
        match ctx.db.all(&query).await {
            Ok(rows) => Answer::value(200, &Value::Array(rows.iter().map(shown).collect())),
            Err(error) => internal(error),
        }
    }

    /// `POST {prefix}/tokens` `{name, days?, read_only?, paths?}`: a new
    /// token, its text in the answer, the only time it is shown; limited
    /// to reading, or to some paths, when the request says so.
    pub(super) async fn token_create(&self, call: RouteCall) -> Answer {
        let (ctx, id) = match self.signed_in(&call).await {
            Ok(found) => found,
            Err(answer) => return answer,
        };
        let sent = body(&call.request);
        let name = sent.get("name").and_then(Value::as_str).map(str::trim);
        let Some(name) = name.filter(|n| !n.is_empty() && n.chars().count() <= 100) else {
            let why = AuthMsg::TokenName.now();
            return Answer::value(400, &json!({ "name": [why] }));
        };
        let days = match sent.get("days") {
            None | Some(Value::Null) => None,
            Some(days) => match days.as_i64().filter(|d| (1..=MOST_DAYS).contains(d)) {
                Some(days) => Some(days),
                None => {
                    let why = AuthMsg::TokenDays { most: MOST_DAYS }.now();
                    return Answer::value(400, &json!({ "days": [why] }));
                }
            },
        };
        let (read_only, paths) = match scope_sent(&sent) {
            Ok(scope) => scope,
            Err(answer) => return answer,
        };
        let (token, prefix, hash) = mint();
        let now = Timestamp::now();
        let insert = Insert::<ApiTokenRow>::new()
            .value(ApiTokenRow::user_id(), id)
            .value(ApiTokenRow::name(), name.to_owned())
            .value(ApiTokenRow::prefix(), prefix)
            .value(ApiTokenRow::hash(), hash)
            .value(ApiTokenRow::created(), now)
            .value(
                ApiTokenRow::expires(),
                days.map(|d| now + SignedDuration::from_hours(24 * d)),
            )
            .value(ApiTokenRow::read_only(), read_only)
            .value(ApiTokenRow::paths(), paths);
        match ctx.db.insert(&insert).await {
            Ok(made) => {
                let mut answer = shown(&made);
                answer["token"] = json!(token);
                Answer::value(201, &answer)
            }
            Err(error) => internal(error),
        }
    }

    /// `DELETE {prefix}/tokens/{id}`: one of the user's tokens revoked; a
    /// 404 for another's, or none.
    pub(super) async fn token_revoke(&self, call: RouteCall) -> Answer {
        let (ctx, user) = match self.signed_in(&call).await {
            Ok(found) => found,
            Err(answer) => return answer,
        };
        let rest = call.rest.as_deref().unwrap_or("").trim_matches('/');
        let Ok(id) = rest.parse::<i64>() else {
            return Answer::error_in(&ApiError::NotFound, &crate::lang::current());
        };
        let delete = Delete::<ApiTokenRow>::new()
            .filter(ApiTokenRow::id().eq(id))
            .filter(ApiTokenRow::user_id().eq(user));
        match ctx.db.delete(&delete).await {
            Ok(0) => Answer::error_in(&ApiError::NotFound, &crate::lang::current()),
            Ok(_) => Answer::new(204),
            Err(error) => internal(error),
        }
    }
}
