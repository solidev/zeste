//! Expressions and conditions into SQL: `Renderer::expr`, `cond`,
//! `compared` and `junction`, each a path resolved in the current scope,
//! a value made a parameter, a long `IN` one array parameter.

use super::{Mode, Renderer, lost_scope, quoted};
use crate::error::Error;
use crate::expr::{Cond, Expr, PathRef};
use crate::value::Value;

/// The aggregates over the rows of one relation that match one filter:
/// Beyond this many values, an `IN (…)` of literals is one array
/// parameter (`= ANY($n)`): shorter lists keep their `IN`.
pub const LONG_IN: usize = 1000;

/// The values as one array parameter, when they are all literals of one
/// kind: numbers, texts, dates, moments, decimals, values of a type of
/// the application's own. Not a list that holds a null, a column or an
/// expression: it keeps its `IN`.
fn literal_array(values: &[Expr]) -> Option<Value> {
    let Some(Expr::Lit(first)) = values.first() else {
        return None;
    };
    let kind = std::mem::discriminant(first);
    let mut literals = Vec::with_capacity(values.len());
    for value in values {
        match value {
            Expr::Lit(Value::Null | Value::IntArray(_) | Value::TextArray(_) | Value::Array(_)) => {
                return None;
            }
            Expr::Lit(literal) if std::mem::discriminant(literal) == kind => {
                literals.push(literal.clone())
            }
            _ => return None,
        }
    }
    Some(match first {
        Value::Int(_) => Value::IntArray(
            literals
                .into_iter()
                .filter_map(|v| match v {
                    Value::Int(i) => Some(i),
                    _ => None,
                })
                .collect(),
        ),
        Value::Text(_) => Value::TextArray(
            literals
                .into_iter()
                .filter_map(|v| match v {
                    Value::Text(t) => Some(t),
                    _ => None,
                })
                .collect(),
        ),
        _ => Value::Array(literals),
    })
}

impl Renderer<'_> {
    /// `top`: the condition is alone in its clause, no parentheses needed.
    /// One side of a comparison. A number is sent as a `bigint`,
    /// whatever the column it is compared with: PostgreSQL would
    /// otherwise type the parameter from the column, and a number that
    /// does not fit an `integer` or a `smallint` (an id read from a URL)
    /// would be an error rather than no row. The column's index is used
    /// all the same.
    fn compared(&mut self, expr: &Expr) -> Result<String, Error> {
        let rendered = self.expr(expr)?;
        Ok(match expr {
            Expr::Lit(Value::Int(_)) => format!("CAST({rendered} AS bigint)"),
            _ => rendered,
        })
    }

    pub(super) fn cond(&mut self, cond: &Cond, top: bool) -> Result<String, Error> {
        Ok(match cond {
            Cond::Cmp(a, op, b) => {
                // `eq(None)` and `ne(None)` are `IS NULL` and `IS NOT NULL`;
                // another comparison to NULL is never true.
                let null = |e: &Expr| matches!(e, Expr::Lit(Value::Null));
                if op.null_rejecting() && (null(a) || null(b)) {
                    return Err(Error::Unsupported(format!(
                        "a comparison with None ({:?}) is never true: write `eq(None)`, \
                         `ne(None)` or `is_null()`",
                        op
                    )));
                }
                let a = self.compared(a)?;
                let b = self.compared(b)?;
                format!("{a} {} {b}", self.d.operator(*op))
            }
            Cond::In(e, values) => {
                let e = self.expr(e)?;
                // A long list of numbers or of texts: one array parameter,
                // `= ANY($n)`. PostgreSQL takes at most 65,535 parameters
                // a statement, and one array plans as fast as the list.
                if values.len() > LONG_IN
                    && let Some(array) = literal_array(values)
                {
                    // Numbers as `bigint`s, as one compared is.
                    let wide = matches!(array, Value::IntArray(_));
                    self.params.push(array);
                    let placeholder = self.d.placeholder(self.params.len());
                    return Ok(match wide {
                        true => format!("{e} = ANY(CAST({placeholder} AS bigint[]))"),
                        false => format!("{e} = ANY({placeholder})"),
                    });
                }
                let mut vals = Vec::new();
                for v in values {
                    vals.push(self.compared(v)?);
                }
                format!("{e} IN ({})", vals.join(", "))
            }
            Cond::InSub(e, sub) => {
                let e = self.expr(e)?;
                let sub = self.select(sub, Mode::Rows, " ")?;
                format!("{e} IN ({sub})")
            }
            Cond::IsNull(e, is_null) => {
                let e = self.expr(e)?;
                format!("{e} IS {}NULL", if *is_null { "" } else { "NOT " })
            }
            Cond::Exists(sub) => {
                let sub = self.select(sub, Mode::Exists, " ")?;
                format!("EXISTS ({sub})")
            }
            Cond::Not(inner) => match &**inner {
                Cond::Exists(_) => format!("NOT {}", self.cond(inner, true)?),
                _ => format!("NOT ({})", self.cond(inner, true)?),
            },
            Cond::NotTrue(inner) => match &**inner {
                // These are never unknown: a plain negation says the same.
                Cond::Exists(_) => format!("NOT {}", self.cond(inner, true)?),
                Cond::IsNull(..) | Cond::Const(_) => format!("NOT ({})", self.cond(inner, true)?),
                _ => format!("({}) IS NOT TRUE", self.cond(inner, true)?),
            },
            Cond::And(parts) => self.junction(parts, " AND ", true, top)?,
            Cond::Or(parts) => self.junction(parts, " OR ", false, top)?,
            Cond::Const(b) => self.d.bool_literal(*b).to_owned(),
            Cond::Expr(e) => self.expr(e)?,
            Cond::Similar {
                text,
                to,
                threshold,
            } => self.similar(text, to, *threshold, top)?,
            Cond::Any { .. } => {
                return Err(Error::Unsupported(
                    "`any(..)` is not accepted in a join condition".to_owned(),
                ));
            }
        })
    }

    /// `text % $1 AND similarity(text, $1) >= $2`: the index finds, by the
    /// setting; the second term holds this threshold, which another of the
    /// statement may be under.
    fn similar(
        &mut self,
        text: &Expr,
        to: &Expr,
        threshold: f32,
        top: bool,
    ) -> Result<String, Error> {
        let (text, to) = (self.expr(text)?, self.expr(to)?);
        self.params.push(Value::Float(threshold.into()));
        let at = self.d.placeholder(self.params.len());
        let lowest = self.similar.map_or(threshold, |t| t.min(threshold));
        self.similar = Some(lowest);
        let both = format!("{text} % {to} AND similarity({text}, {to}) >= {at}");
        Ok(if top { both } else { format!("({both})") })
    }

    fn junction(
        &mut self,
        parts: &[Cond],
        op: &str,
        empty: bool,
        top: bool,
    ) -> Result<String, Error> {
        match parts {
            [] => Ok(self.d.bool_literal(empty).to_owned()),
            [one] => self.cond(one, top),
            _ => {
                let mut out = Vec::new();
                for p in parts {
                    out.push(self.cond(p, false)?);
                }
                let joined = out.join(op);
                Ok(if top { joined } else { format!("({joined})") })
            }
        }
    }

    pub(super) fn expr(&mut self, expr: &Expr) -> Result<String, Error> {
        Ok(match expr {
            Expr::Col(path) => {
                let scope = self.scopes.last_mut().ok_or_else(lost_scope)?;
                let alias = scope.register(path)?;
                format!("{}.{}", self.q(&alias), self.q(path.col))
            }
            Expr::Outer(path) => self.outer_column(path)?,
            Expr::Extra(name) => self.extra(name)?,
            Expr::Alias { alias, col } => format!("{}.{}", self.q(alias), self.q(col)),
            Expr::Lit(Value::Null) => "NULL".to_owned(),
            Expr::Lit(value) => {
                self.params.push(value.clone());
                self.d.placeholder(self.params.len())
            }
            Expr::Func(name, args) => {
                let mut out = Vec::new();
                for a in args {
                    out.push(self.expr(a)?);
                }
                format!("{name}({})", out.join(", "))
            }
            Expr::Sub(sub) => format!("({})", self.select(sub, Mode::Rows, " ")?),
            Expr::Raw(sql) => (*sql).to_owned(),
            Expr::Quoted(text) => quoted::text(text),
            Expr::Zone(zone) => quoted::zone(zone)?,
            Expr::Wrapped(template, inner) => {
                let inner = self.expr(inner)?;
                let sql = template.replace("{}", &inner);
                match enclosed(template) {
                    true => sql,
                    false => format!("({sql})"),
                }
            }
            Expr::Case { whens, default } => self.case(whens, default.as_deref())?,
            Expr::Filtered(call, cond) => self.filtered(call, cond)?,
            Expr::Over {
                call,
                partition,
                order,
            } => self.over(call, partition, order)?,
            Expr::Cast(inner, sql_type) => format!("CAST({} AS {sql_type})", self.expr(inner)?),
            Expr::Aggregate {
                func,
                root,
                hops,
                arg,
                filter,
                cast,
                grouped,
            } => match grouped {
                true => self.grouped_aggregate(func, root, hops, arg, filter, *cast)?,
                false => self.aggregate(func, root, hops, arg, filter, *cast)?,
            },
            Expr::Infix(left, op, right) => {
                let left = self.expr(left)?;
                let right = self.expr(right)?;
                format!("({left} {op} {right})")
            }
            Expr::Json { base, steps, text } => {
                let base = self.expr(base)?;
                let mut out = Vec::new();
                for step in steps {
                    out.push(self.expr(step)?);
                }
                self.d.json_path(&base, &out, *text)
            }
            Expr::OrderedAgg(name, arg, others) => {
                let arg = self.expr(arg)?;
                let mut args = vec![arg.clone()];
                for other in others {
                    args.push(self.expr(other)?);
                }
                format!("{name}({} ORDER BY {arg})", args.join(", "))
            }
        })
    }

    /// A path of an enclosing query: the nearest one on the path's table,
    /// or the one just outside.
    fn outer_column(&mut self, path: &PathRef) -> Result<String, Error> {
        let n = self.scopes.len();
        if n < 2 {
            return Err(Error::NoOuterScope {
                column: path.dotted(),
            });
        }
        // The nearest enclosing query on the path's table: the one
        // just outside, or one further out.
        let outer = self.scopes[..n - 1]
            .iter()
            .rposition(|scope| scope.root == path.root)
            .unwrap_or(n - 2);
        let alias = self.scopes[outer].register(path)?;
        Ok(format!("{}.{}", self.q(&alias), self.q(path.col)))
    }

    /// An extra value of the query: its own expression, or the column of
    /// the source it comes from (a union's branches).
    fn extra(&mut self, name: &str) -> Result<String, Error> {
        let scope = self.scopes.last().ok_or_else(lost_scope)?;
        let Some((_, value)) = scope.extras.iter().find(|(n, _)| n == name) else {
            return Err(Error::Unsupported(format!(
                "the query has no extra value named `{name}`"
            )));
        };
        match value.clone() {
            Some(own) => self.expr(&own),
            None => {
                let alias = self.scopes.last().ok_or_else(lost_scope)?.alias.clone();
                Ok(format!("{}.{}", self.q(&alias), self.q(name)))
            }
        }
    }
}

/// Is a template one term already: a call (`lower({})`, `CAST({} AS
/// text)`), an array (`ARRAY[{}]`) or a parenthesised expression?
/// Otherwise (`{} ~ 'x'`), it is put in parentheses, so that what follows
/// it applies to it whole.
fn enclosed(template: &str) -> bool {
    let t = template.trim();
    let rest = t.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    let close = match rest.chars().next() {
        Some('(') => ')',
        Some('[') => ']',
        _ => return false,
    };
    let open = if close == ')' { '(' } else { '[' };
    // The bracket opened is closed by the last character, and not before.
    let mut depth = 0usize;
    let mut quoted = false;
    for (at, c) in rest.char_indices() {
        match c {
            '\'' => quoted = !quoted,
            c if c == open && !quoted => depth += 1,
            c if c == close && !quoted => {
                depth -= 1;
                if depth == 0 {
                    return at + 1 == rest.len();
                }
            }
            _ => {}
        }
    }
    false
}
