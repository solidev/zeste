//! A vector cast to a dimension: `CAST(column AS vector(1024))`. The
//! cast's type is a `&'static str` in an expression; each type and
//! dimension is written once and kept, so a search run many times does
//! not grow the memory (an application has a few dimensions, one per
//! embedding model).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::expr::Expr;

/// `CAST(expr AS <type>(n))`.
pub fn with_dimensions(expr: Expr, type_name: &'static str, n: u16) -> Expr {
    Expr::Cast(Box::new(expr), sql_type(type_name, n))
}

/// `vector(1024)`, written once per type and dimension.
fn sql_type(type_name: &'static str, n: u16) -> &'static str {
    static TYPES: OnceLock<Mutex<HashMap<(&'static str, u16), &'static str>>> = OnceLock::new();
    let types = TYPES.get_or_init(Default::default);
    // A poisoned lock still holds a map that is right: entries are only
    // ever added, whole.
    let mut types = types
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    types
        .entry((type_name, n))
        .or_insert_with(|| Box::leak(format!("{type_name}({n})").into_boxed_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_type_and_dimension_is_written_once() {
        let a = sql_type("vector", 1024);
        let b = sql_type("vector", 1024);
        assert_eq!(a, "vector(1024)");
        assert!(std::ptr::eq(a, b));
        assert_eq!(sql_type("halfvec", 3), "halfvec(3)");
    }
}
