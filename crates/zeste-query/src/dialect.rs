//! What varies from one SQL engine to another. The resolver only knows this
//! trait; each engine is an implementation behind a feature.

#[cfg(feature = "postgres")]
mod postgres;
#[cfg(feature = "postgres")]
pub use postgres::Postgres;

use crate::expr::Op;

/// An SQL engine, as the renderer writes for it: its placeholders, its
/// quoting, its literals and operators. [`Postgres`] is the one written.
pub trait Dialect {
    /// The engine's name (`postgres`), for messages.
    fn name(&self) -> &'static str;

    /// Bound parameter number `index` (starting at 1). Parameters are
    /// numbered: their order in the text is free.
    fn placeholder(&self, index: usize) -> String;

    /// A name (a table, a column, an alias) quoted: `"name"`, a quote in it
    /// doubled.
    fn quote(&self, ident: &str) -> String {
        format!("\"{}\"", ident.replace('"', "\"\""))
    }

    /// A boolean written in the SQL text (`TRUE`, `FALSE`).
    fn bool_literal(&self, value: bool) -> &'static str {
        if value { "TRUE" } else { "FALSE" }
    }

    /// A part of a JSON value, `base` and its steps rendered: `(base ->
    /// 'a' ->> 'b')`, the last step's text when `text`; the whole value's
    /// text (`base #>> '{}'`) without a step.
    fn json_path(&self, base: &str, steps: &[String], text: bool) -> String {
        let Some((last, before)) = steps.split_last() else {
            return match text {
                true => format!("({base} #>> '{{}}')"),
                false => base.to_owned(),
            };
        };
        let mut out = format!("({base}");
        for step in before {
            out.push_str(&format!(" -> {step}"));
        }
        let arrow = if text { "->>" } else { "->" };
        out.push_str(&format!(" {arrow} {last})"));
        out
    }

    /// The SQL of an operator (`=`, `ILIKE`, `@>`).
    fn operator(&self, op: Op) -> &'static str {
        match op {
            Op::Eq => "=",
            Op::Ne => "<>",
            Op::Lt => "<",
            Op::Le => "<=",
            Op::Gt => ">",
            Op::Ge => ">=",
            Op::Like => "LIKE",
            Op::ILike => "ILIKE",
            Op::Contains => "@>",
            Op::Overlaps => "&&",
            Op::HasKey => "?",
            Op::HasAnyKey => "?|",
            Op::HasAllKeys => "?&",
            Op::DistinctFrom => "IS DISTINCT FROM",
            Op::NotDistinctFrom => "IS NOT DISTINCT FROM",
        }
    }
}
