//! A plural rule as Rust source: what the macros write into the code, so
//! that a count's form is computed without reading anything.

use super::{Expr, PluralForms};

impl PluralForms {
    /// A Rust expression of `n` (a `u64` in scope) whose value is the
    /// form's index, a `usize` below [`PluralForms::count`]:
    /// `{ let f: u64 = …; if f < 2 { f as usize } else { 1 } }`.
    pub fn to_rust(&self) -> String {
        let last = self.count - 1;
        format!(
            "{{ let f: u64 = {}; if f < {last}u64 {{ f as usize }} else {{ {last}usize }} }}",
            self.rule.to_rust()
        )
    }
}

impl Expr {
    /// The expression as Rust of `n: u64`, of type `u64`, computing as
    /// [`Expr::eval`] does (no overflow, no division by zero).
    pub fn to_rust(&self) -> String {
        match self {
            Expr::N => "n".to_owned(),
            Expr::Number(value) => format!("{value}u64"),
            Expr::Not(e) => format!("(({} == 0) as u64)", e.to_rust()),
            Expr::If(c, a, b) => format!(
                "(if {} != 0 {{ {} }} else {{ {} }})",
                c.to_rust(),
                a.to_rust(),
                b.to_rust()
            ),
            Expr::Binary(op, a, b) => binary(op, &a.to_rust(), &b.to_rust()),
        }
    }
}

/// `a op b` in Rust.
fn binary(op: &str, a: &str, b: &str) -> String {
    match op {
        "||" | "&&" => format!("(({a} != 0 {op} {b} != 0) as u64)"),
        "==" | "!=" | "<" | "<=" | ">" | ">=" => format!("(({a} {op} {b}) as u64)"),
        "+" => format!("{a}.wrapping_add({b})"),
        "-" => format!("{a}.wrapping_sub({b})"),
        "*" => format!("{a}.wrapping_mul({b})"),
        "/" => format!("{a}.checked_div({b}).unwrap_or(0)"),
        _ => format!("{a}.checked_rem({b}).unwrap_or(0)"),
    }
}
