//! Keyset pagination: a [`Cursor`] holds the values of the ordering's
//! columns at the edge of a page, encoded in base64, and the way it reads
//! ([`Way`]); [`cursor_page`] reads the rows past it from an index
//! ([`beyond`], the condition `(a, b) > (x, y)` written column by column
//! for mixed directions), and gives the next and previous cursors.
//!
//! `value.rs` holds the values a cursor carries: read from a row, bound back
//! from its JSON.

#[cfg(test)]
mod tests;
mod value;

use base64::Engine as _;
use serde_json::json;
use zeste_db::{FromPartialRow, FromRow, Row};
use zeste_query::{Cond, Expr, Keyed, Model, Op, OrderItem, Query, SelectItem, Value};

use super::walk::Walk;
use super::{CURSOR_PARAM, CursorNav};
use crate::auth::Ctx;
use crate::error::ApiError;
use crate::params::RawParams as _;
use value::{read_value, value_of};

/// Which way a cursor reads from its position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// The rows after it: a `next`.
    After,
    /// The rows before it: a `prev`.
    Before,
}

/// A cursor, as the client sends it back: base64url of a small JSON,
/// `{"o": ordering, "k": kinds, "v": values, "d": "n" | "p"}`. Not signed:
/// a cursor written by hand only moves the position; its values are bound
/// as parameters, and one of another type is a 400.
#[derive(Debug, Clone, PartialEq)]
struct Cursor {
    /// The name of the ordering it was made for (`-date,id`).
    ordering: String,
    /// The values of the ordering's terms at the position, each with its
    /// kind (a letter: `i` an integer, `t` a text, `d` a date, `e` an
    /// enum's label…).
    values: Vec<(char, serde_json::Value)>,
    way: Way,
}

impl Cursor {
    fn encode(&self) -> String {
        let kinds: String = self.values.iter().map(|(kind, _)| *kind).collect();
        let values: Vec<&serde_json::Value> = self.values.iter().map(|(_, value)| value).collect();
        let json = json!({
            "o": self.ordering,
            "k": kinds,
            "v": values,
            "d": match self.way { Way::After => "n", Way::Before => "p" },
        });
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json.to_string())
    }

    fn decode(raw: &str) -> Option<Cursor> {
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(raw.trim().trim_end_matches('='))
            .ok()?;
        let json: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        let ordering = json.get("o")?.as_str()?.to_owned();
        let kinds: Vec<char> = json.get("k")?.as_str()?.chars().collect();
        let values = json.get("v")?.as_array()?;
        if kinds.len() != values.len() {
            return None;
        }
        let way = match json.get("d")?.as_str()? {
            "n" => Way::After,
            "p" => Way::Before,
            _ => return None,
        };
        Some(Cursor {
            ordering,
            values: kinds.into_iter().zip(values.iter().cloned()).collect(),
            way,
        })
    }
}

fn not_a_cursor() -> ApiError {
    ApiError::BadRequest(crate::Msg::NotACursor.into())
}

/// A page read from a cursor's position, or the first one.
pub(super) async fn cursor_page<M>(
    ctx: &Ctx,
    query: Query<M>,
    order: Vec<OrderItem>,
    ordering: &str,
    size: u64,
    columns: Option<&[&'static str]>,
    walk: Walk,
) -> Result<(CursorNav, Vec<M>), ApiError>
where
    M: Keyed + FromRow + FromPartialRow + Send + Sync,
{
    let order = seek_order::<M>(order, ordering)?;
    let cursor = asked_cursor(ctx, ordering, order.len())?;
    let (way, condition) = match &cursor {
        None => (Way::After, None),
        Some(cursor) => (cursor.way, Some(cursor.condition(&order)?)),
    };
    let mut page = query;
    if let Some(condition) = condition {
        page = page.filter(condition);
    }
    let page = page.order_by(turned(&order, way)).limit(size + 1);
    let then: Vec<SelectItem> = order
        .iter()
        .map(|item| SelectItem {
            expr: item.expr.clone(),
            alias: None,
        })
        .collect();
    let first = walk.first(&ctx.db);
    let rows = match first.all_then(&page, columns, then.clone()).await {
        Err(failed) => match walk.again(&failed, page) {
            Some(page) => ctx.db.all_then(&page, columns, then).await,
            None => Err(failed),
        },
        rows => rows,
    };
    let mut rows = rows.map_err(|e| read_error(e, cursor.as_ref()))?;
    let more = rows.len() as u64 > size;
    rows.truncate(size as usize);
    if way == Way::Before {
        rows.reverse();
    }
    let (next, prev) = beside(&rows, ordering, order.len(), way, more, cursor.as_ref())?;
    let rows = rows.into_iter().map(|(model, _)| model).collect();
    Ok((CursorNav { size, next, prev }, rows))
}

/// The cursor the request sends, when it sends one: refused when it does
/// not read, holds another ordering, or not one value per term.
fn asked_cursor(ctx: &Ctx, ordering: &str, terms: usize) -> Result<Option<Cursor>, ApiError> {
    let Some(raw) = ctx.params.value(CURSOR_PARAM) else {
        return Ok(None);
    };
    let cursor = Cursor::decode(raw).ok_or_else(not_a_cursor)?;
    if cursor.ordering != ordering {
        let (given, asked) = (cursor.ordering.clone(), ordering.to_string());
        return Err(ApiError::BadRequest(
            crate::Msg::CursorOrdering { given, asked }.into(),
        ));
    }
    if cursor.values.len() != terms {
        return Err(not_a_cursor());
    }
    Ok(Some(cursor))
}

impl Cursor {
    /// The rows beyond its position, its way, in `order` ([`beyond`]).
    fn condition(&self, order: &[OrderItem]) -> Result<Cond, ApiError> {
        let values = self
            .values
            .iter()
            .map(|(kind, value)| value_of(*kind, value).ok_or_else(not_a_cursor))
            .collect::<Result<Vec<Value>, ApiError>>()?;
        Ok(beyond(&turned(order, self.way), &values))
    }

    /// The way back, from a position past which nothing is left (the rows
    /// were deleted since): `(next, prev)`.
    fn back(&self) -> (Option<String>, Option<String>) {
        let back = Cursor {
            way: match self.way {
                Way::After => Way::Before,
                Way::Before => Way::After,
            },
            ..self.clone()
        }
        .encode();
        match self.way {
            Way::After => (None, Some(back)),
            Way::Before => (Some(back), None),
        }
    }
}

/// `order` as a page read `way` reads it: reversed before a position.
fn turned(order: &[OrderItem], way: Way) -> Vec<OrderItem> {
    match way {
        Way::After => order.to_vec(),
        Way::Before => order.iter().cloned().map(OrderItem::reversed).collect(),
    }
}

/// A read refused: a value of a cursor written by hand that its column
/// cannot take is the cursor's fault (refused by the driver, or by the
/// server: an enum's label that is not one of its, an enum's label for a
/// column of another type).
fn read_error(e: zeste_db::Error, cursor: Option<&Cursor>) -> ApiError {
    if cursor.is_some() && e.is_parameter() {
        return not_a_cursor();
    }
    if cursor.is_some_and(|c| c.values.iter().any(|(kind, _)| *kind == 'e'))
        && matches!(e.sql_state(), Some(("22P02" | "22P03", _)))
    {
        return not_a_cursor();
    }
    e.into()
}

/// The cursors of the pages beside, `(next, prev)`: after the last row,
/// before the first. Coming from a cursor, the page it came from is
/// there; nothing there, the way back.
fn beside<M>(
    rows: &[(M, Row)],
    ordering: &str,
    terms: usize,
    way: Way,
    more: bool,
    cursor: Option<&Cursor>,
) -> Result<(Option<String>, Option<String>), ApiError> {
    let (Some((_, first)), Some((_, last))) = (rows.first(), rows.last()) else {
        return Ok(cursor.map_or((None, None), Cursor::back));
    };
    let after = match way {
        Way::After => more,
        Way::Before => true,
    };
    let before = match way {
        Way::After => cursor.is_some(),
        Way::Before => more,
    };
    Ok((
        after
            .then(|| position(last, ordering, terms, Way::After))
            .transpose()?,
        before
            .then(|| position(first, ordering, terms, Way::Before))
            .transpose()?,
    ))
}

/// The cursor at `row`, reading `way`: the values of the ordering's terms,
/// read after the row's own columns.
fn position(row: &Row, ordering: &str, terms: usize, way: Way) -> Result<String, ApiError> {
    let start = row.len() - terms;
    let values = (start..row.len())
        .map(|i| read_value(row, i, ordering))
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok(Cursor {
        ordering: ordering.to_owned(),
        values,
        way,
    }
    .encode())
}

/// The ordering a cursor follows: its terms up to the model's key (which
/// names one row: what comes after it orders nothing), each a column, its
/// nulls placed in words.
fn seek_order<M: Model>(order: Vec<OrderItem>, ordering: &str) -> Result<Vec<OrderItem>, ApiError> {
    let mut terms = Vec::new();
    for item in order {
        let Expr::Col(path) = &item.expr else {
            return Err(ApiError::Internal(format!(
                "the ordering `{ordering}` of `{}` orders by a value computed (an aggregate, an \
                 annotation): a cursor follows columns. `zeste check` says so.",
                M::TABLE
            )));
        };
        let key = path.hops.is_empty() && path.root == M::TABLE && path.col == M::PK;
        terms.push(item.nulls_explicit());
        if key {
            break;
        }
    }
    Ok(terms)
}

/// The rows strictly beyond a position in the order of `terms`: after it,
/// or before it with the terms reversed ([`OrderItem::reversed`]). What a
/// cursor's page is filtered by; a query of your own can be too (keyset
/// pagination by hand), its terms ending with a unique column.
///
/// Every term in one direction and none null: a row comparison,
/// `(date, id) > ($1, $2)`, which an index on `(date, id)` serves. Mixed
/// directions or nulls: the comparison spelt out, `date < $1 OR (date =
/// $1 AND (name > $2 OR (name = $2 AND id < $3)))`, the first term's bound
/// added (`date <= $1`) for the index to start from.
///
/// PostgreSQL puts the nulls last ascending and first descending: after a
/// null ascending comes nothing of that term; after a value ascending, the
/// nulls; after a null descending, every value.
pub fn beyond(terms: &[OrderItem], values: &[Value]) -> Cond {
    let lit = |v: &Value| Expr::Lit(v.clone());
    let simple = !terms.is_empty()
        && terms.iter().all(|t| t.desc == terms[0].desc && !t.nullable)
        && !values.contains(&Value::Null);
    if simple {
        let op = if terms[0].desc { Op::Lt } else { Op::Gt };
        if terms.len() == 1 {
            return Cond::Cmp(terms[0].expr.clone(), op, lit(&values[0]));
        }
        return Cond::Cmp(
            Expr::Func("ROW", terms.iter().map(|t| t.expr.clone()).collect()),
            op,
            Expr::Func("ROW", values.iter().map(lit).collect()),
        );
    }
    let equal = |t: &OrderItem, v: &Value| match v {
        Value::Null => Cond::IsNull(t.expr.clone(), true),
        v => Cond::Cmp(t.expr.clone(), Op::Eq, lit(v)),
    };
    let past = |t: &OrderItem, v: &Value| -> Option<Cond> {
        match (t.desc, v) {
            (false, Value::Null) => None,
            (false, v) if t.nullable => Some(Cond::Or(vec![
                Cond::Cmp(t.expr.clone(), Op::Gt, lit(v)),
                Cond::IsNull(t.expr.clone(), true),
            ])),
            (false, v) => Some(Cond::Cmp(t.expr.clone(), Op::Gt, lit(v))),
            (true, Value::Null) => Some(Cond::IsNull(t.expr.clone(), false)),
            (true, v) => Some(Cond::Cmp(t.expr.clone(), Op::Lt, lit(v))),
        }
    };
    let mut branches = Vec::new();
    for (i, (term, value)) in terms.iter().zip(values).enumerate() {
        if let Some(past) = past(term, value) {
            let mut branch: Vec<Cond> = terms[..i]
                .iter()
                .zip(values)
                .map(|(t, v)| equal(t, v))
                .collect();
            branch.push(past);
            branches.push(match branch.len() {
                1 => branch.remove(0),
                _ => Cond::And(branch),
            });
        }
    }
    let spelt = match branches.len() {
        0 => Cond::Const(false),
        1 => branches.remove(0),
        _ => Cond::Or(branches),
    };
    // Where the index starts reading: the first term's bound.
    match (terms.first(), values.first()) {
        (Some(first), Some(value)) if !first.nullable && *value != Value::Null => {
            let op = if first.desc { Op::Le } else { Op::Ge };
            Cond::And(vec![Cond::Cmp(first.expr.clone(), op, lit(value)), spelt])
        }
        _ => spelt,
    }
}
