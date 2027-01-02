//! The algebra: untyped expressions and conditions. The typed layer lives
//! in [`crate::path`].

use std::ops::{BitAnd, BitOr, Not};

use crate::meta::Hop;
use crate::query::Select;
use crate::value::Value;

/// An untyped path: starting table, hops, final column.
#[derive(Debug, Clone)]
pub struct PathRef {
    /// The table it starts from.
    pub root: &'static str,
    /// The relations crossed, in order.
    pub hops: Vec<&'static Hop>,
    /// The column at the end.
    pub col: &'static str,
}

impl PathRef {
    /// `relation__relation__column`, for messages and output aliases.
    pub fn dotted(&self) -> String {
        let mut parts: Vec<&str> = self.hops.iter().map(|h| h.name).collect();
        parts.push(self.col);
        parts.join("__")
    }
}

/// An SQL expression, as a path's methods and the functions of
/// [`func`](crate::func) build it: what the renderer writes.
#[derive(Debug, Clone)]
pub enum Expr {
    /// A path from the table of the current query.
    Col(PathRef),
    /// A path from the table of the enclosing query.
    Outer(PathRef),
    /// Column of a named source (CTE, link table).
    Alias {
        /// The source's alias.
        alias: String,
        /// The column.
        col: String,
    },
    /// A value, sent as a parameter (`NULL` written as is).
    Lit(Value),
    /// A function call: its name and arguments.
    Func(&'static str, Vec<Expr>),
    /// Scalar subquery.
    Sub(Box<Select>),
    /// `(left <operator> right)`, for operators that are not comparisons
    /// (`->>` on JSON).
    Infix(Box<Expr>, &'static str, Box<Expr>),
    /// An aggregate over its argument in the argument's own order, with
    /// its other arguments after it: `ARRAY_AGG(x ORDER BY x)`,
    /// `string_agg(x, sep ORDER BY x)`.
    OrderedAgg(&'static str, Box<Expr>, Vec<Expr>),
    /// `template` with `{}` replaced by the rendered expression: a cast, a
    /// function with fixed arguments. The template is part of the program,
    /// never user input.
    Wrapped(&'static str, Box<Expr>),
    /// `CAST(expr AS type)`: the type an SQL name
    /// ([`SqlType::SQL`](crate::SqlType::SQL)).
    Cast(Box<Expr>, &'static str),
    /// `CASE WHEN cond THEN value … [ELSE default] END`: a conditional
    /// value ([`func::case`](crate::func::case)).
    Case {
        /// The branches, in order: a condition and its value.
        whens: Vec<(Cond, Expr)>,
        /// The value where no branch holds; `NULL` without one.
        default: Option<Box<Expr>>,
    },
    /// `call FILTER (WHERE cond)`: an aggregate of the rows that match
    /// ([`Aggregate::filter`](crate::path::Aggregate::filter)).
    Filtered(Box<Expr>, Box<Cond>),
    /// A function computed over a window (`row_number() OVER (PARTITION
    /// BY … ORDER BY …)`): [`func::Window`](crate::func::Window).
    Over {
        /// The function, or the aggregate.
        call: Box<Expr>,
        /// `PARTITION BY`'s keys.
        partition: Vec<Expr>,
        /// `ORDER BY`'s terms.
        order: Vec<crate::path::OrderItem>,
    },
    /// An aggregate over the rows at the end of a relation from the current
    /// row: `COUNT(*)` without `arg`, `func(arg)` with one. `filter` keeps
    /// some of the rows; it and `arg` are written from the related row.
    /// `cast` is the SQL type the result is converted to.
    Aggregate {
        /// The aggregate function (`COUNT`, `SUM`…).
        func: &'static str,
        /// The table the relation starts from.
        root: &'static str,
        /// The relation's hops.
        hops: Vec<&'static Hop>,
        /// What is aggregated; `None` for `COUNT(*)`.
        arg: Option<Box<Expr>>,
        /// Which related rows count.
        filter: Option<Box<Cond>>,
        /// The SQL type the result is cast to.
        cast: Option<&'static str>,
        /// Computed for every row at once, by a grouped query joined to the
        /// enclosing one, instead of a sub-query per row.
        grouped: bool,
    },
    /// A value a query adds to its rows under a name (`Query::extra`), read
    /// in that query or in the union it is a branch of.
    Extra(String),
    /// A text written in the SQL as a quoted literal (`'month'`, `'UTC'`),
    /// never a parameter: the same expression selected and grouped by is
    /// then the same text. Program text, never user input.
    Quoted(&'static str),
    /// A time zone, written in the SQL as [`Quoted`](Expr::Quoted) is: its
    /// IANA name, or a fixed offset as an interval.
    Zone(jiff::tz::TimeZone),
    /// Constant SQL fragment (the `*` of `COUNT(*)`), never user input.
    Raw(&'static str),
    /// A part of a JSON value: `base -> 'a' -> 2`, `->>` at the last step
    /// for its text ([`Dialect::json_path`](crate::Dialect::json_path)).
    Json {
        /// The JSON value (a column).
        base: Box<Expr>,
        /// The keys and indexes, in order.
        steps: Vec<Expr>,
        /// The last step's text (`->>`) rather than its JSON.
        text: bool,
    },
}

/// A binary operator of a condition; its SQL is the dialect's
/// ([`Dialect::operator`](crate::Dialect::operator)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// `=`
    Eq,
    /// `<>`
    Ne,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `LIKE`
    Like,
    /// Case-insensitive `LIKE`.
    ILike,
    /// Array containment: the left array holds every element of the right one.
    Contains,
    /// The arrays share an element (`&&`): Django's `overlap`.
    Overlaps,
    /// The JSON object has the key (`?`): Django's `has_key`.
    HasKey,
    /// It has at least one of the keys (`?|`): Django's `has_any_keys`.
    HasAnyKey,
    /// It has every one of the keys (`?&`): Django's `has_keys`.
    HasAllKeys,
    /// `IS DISTINCT FROM`: `<>` where NULL is a value.
    DistinctFrom,
    /// `IS NOT DISTINCT FROM`: `=` where NULL is a value.
    NotDistinctFrom,
}

impl Op {
    /// False as soon as an operand is NULL: allows promotion to `INNER JOIN`.
    pub fn null_rejecting(self) -> bool {
        !matches!(self, Op::DistinctFrom | Op::NotDistinctFrom)
    }
}

/// A condition: what `filter`, `exclude` and `having` take, built by a
/// path's methods (`Station::name().eq("Rennes")`) and combined with `&`,
/// `|`, `!`.
#[derive(Debug, Clone)]
pub enum Cond {
    /// `left <op> right`.
    Cmp(Expr, Op, Expr),
    /// `IN (…)` a list.
    In(Expr, Vec<Expr>),
    /// `IN (SELECT …)`.
    InSub(Expr, Box<Select>),
    /// `true`: IS NULL; `false`: IS NOT NULL.
    IsNull(Expr, bool),
    /// `EXISTS (SELECT …)`.
    Exists(Box<Select>),
    /// There is a row related through `hops` that satisfies `inner`: all the
    /// conditions of `inner` apply to the same row.
    Any {
        /// The table the relation starts from.
        root: &'static str,
        /// The relation's hops.
        hops: Vec<&'static Hop>,
        /// What the related row satisfies.
        inner: Box<Cond>,
    },
    /// All of them (`AND`); none is true.
    And(Vec<Cond>),
    /// One of them (`OR`); none is false.
    Or(Vec<Cond>),
    /// `NOT`.
    Not(Box<Cond>),
    /// Every row the condition does not match, those where it is unknown
    /// (a NULL in it) included: `(c) IS NOT TRUE`. What `exclude` means.
    NotTrue(Box<Cond>),
    /// `TRUE` or `FALSE`.
    Const(bool),
    /// An expression that is itself true or false (`a @@ b`).
    Expr(Expr),
    /// `text` is similar to `to`, by trigrams, from `threshold` on (0 to
    /// 1): `text % to AND similarity(text, to) >= threshold`. The first
    /// term is an index's; it reads its threshold from a setting, which
    /// the statement carries ([`Sql::settings`](crate::Sql::settings)).
    Similar {
        /// The text searched.
        text: Expr,
        /// The text it is compared with.
        to: Expr,
        /// How close they are at least.
        threshold: f32,
    },
}

impl Cond {
    /// All of `conds` (`AND`); none is always true.
    pub fn and(conds: Vec<Cond>) -> Cond {
        Cond::And(conds)
    }
}

impl BitAnd for Cond {
    type Output = Cond;
    fn bitand(self, rhs: Cond) -> Cond {
        match (self, rhs) {
            (Cond::And(mut a), Cond::And(b)) => {
                a.extend(b);
                Cond::And(a)
            }
            (Cond::And(mut a), b) => {
                a.push(b);
                Cond::And(a)
            }
            (a, Cond::And(mut b)) => {
                b.insert(0, a);
                Cond::And(b)
            }
            (a, b) => Cond::And(vec![a, b]),
        }
    }
}

impl BitOr for Cond {
    type Output = Cond;
    fn bitor(self, rhs: Cond) -> Cond {
        match (self, rhs) {
            (Cond::Or(mut a), Cond::Or(b)) => {
                a.extend(b);
                Cond::Or(a)
            }
            (Cond::Or(mut a), b) => {
                a.push(b);
                Cond::Or(a)
            }
            (a, Cond::Or(mut b)) => {
                b.insert(0, a);
                Cond::Or(b)
            }
            (a, b) => Cond::Or(vec![a, b]),
        }
    }
}

impl Not for Cond {
    type Output = Cond;
    fn not(self) -> Cond {
        match self {
            Cond::Not(inner) => *inner,
            Cond::Const(b) => Cond::Const(!b),
            other => Cond::Not(Box::new(other)),
        }
    }
}

/// The tables an expression reads, through its relations: each hop's
/// target, and a many-to-many's link table. `None` when it cannot be told
/// (a sub-query, a value of a named source): what reads it must not be
/// kept as if it read only its own table.
pub fn tables_read(expr: &Expr) -> Option<Vec<&'static str>> {
    let mut out = Vec::new();
    expr_tables(expr, &mut out)?;
    out.sort_unstable();
    out.dedup();
    Some(out)
}

fn hop_tables(hops: &[&'static Hop], out: &mut Vec<&'static str>) {
    for hop in hops {
        out.push(hop.to_table);
        if let crate::meta::HopKind::M2m { through, .. } = hop.kind {
            out.push(through);
        }
    }
}

fn expr_tables(expr: &Expr, out: &mut Vec<&'static str>) -> Option<()> {
    match expr {
        Expr::Col(path) | Expr::Outer(path) => {
            out.push(path.root);
            hop_tables(&path.hops, out);
        }
        Expr::Lit(_) | Expr::Raw(_) | Expr::Quoted(_) | Expr::Zone(_) => {}
        Expr::Func(_, args) => {
            for arg in args {
                expr_tables(arg, out)?;
            }
        }
        Expr::Infix(a, _, b) => {
            expr_tables(a, out)?;
            expr_tables(b, out)?;
        }
        Expr::Json { base, steps, .. } => {
            expr_tables(base, out)?;
            for step in steps {
                expr_tables(step, out)?;
            }
        }
        Expr::OrderedAgg(_, arg, others) => {
            expr_tables(arg, out)?;
            for other in others {
                expr_tables(other, out)?;
            }
        }
        Expr::Wrapped(_, arg) | Expr::Cast(arg, _) => expr_tables(arg, out)?,
        Expr::Aggregate {
            root,
            hops,
            arg,
            filter,
            ..
        } => {
            out.push(root);
            hop_tables(hops, out);
            if let Some(arg) = arg {
                expr_tables(arg, out)?;
            }
            if let Some(filter) = filter {
                cond_tables(filter, out)?;
            }
        }
        Expr::Case { whens, default } => {
            for (cond, value) in whens {
                cond_tables(cond, out)?;
                expr_tables(value, out)?;
            }
            if let Some(default) = default {
                expr_tables(default, out)?;
            }
        }
        Expr::Filtered(call, cond) => {
            expr_tables(call, out)?;
            cond_tables(cond, out)?;
        }
        Expr::Over {
            call,
            partition,
            order,
        } => {
            expr_tables(call, out)?;
            for e in partition.iter().chain(order.iter().map(|o| &o.expr)) {
                expr_tables(e, out)?;
            }
        }
        Expr::Sub(_) | Expr::Alias { .. } | Expr::Extra(_) => return None,
    }
    Some(())
}

fn cond_tables(cond: &Cond, out: &mut Vec<&'static str>) -> Option<()> {
    match cond {
        Cond::Cmp(a, _, b) => {
            expr_tables(a, out)?;
            expr_tables(b, out)?;
        }
        Cond::Similar { text, to, .. } => {
            expr_tables(text, out)?;
            expr_tables(to, out)?;
        }
        Cond::In(e, values) => {
            expr_tables(e, out)?;
            for value in values {
                expr_tables(value, out)?;
            }
        }
        Cond::IsNull(e, _) | Cond::Expr(e) => expr_tables(e, out)?,
        Cond::Any { root, hops, inner } => {
            out.push(root);
            hop_tables(hops, out);
            cond_tables(inner, out)?;
        }
        Cond::And(parts) | Cond::Or(parts) => {
            for part in parts {
                cond_tables(part, out)?;
            }
        }
        Cond::Not(inner) | Cond::NotTrue(inner) => cond_tables(inner, out)?,
        Cond::Const(_) => {}
        Cond::InSub(..) | Cond::Exists(_) => return None,
    }
    Some(())
}
