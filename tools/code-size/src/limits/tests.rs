//! The limits a file and a function are held to.

use super::*;
use crate::measure::measure;

fn file(kind: Kind, src: &str) -> File {
    File {
        path: "x.rs".into(),
        krate: "x".into(),
        kind,
        measured: measure(src).unwrap(),
    }
}

/// A function of `n` lines: `fn`, `n - 2` statements, `}`; ending with a
/// `quote!` of `quoted` lines when `quoted > 0`.
fn function(n: usize, quoted: usize) -> String {
    let mut src = String::from("fn f() -> T {\n");
    for i in 0..n - 2 - quoted {
        src.push_str(&format!("    let a{i} = {i};\n"));
    }
    if quoted > 0 {
        src.push_str("    quote! {\n");
        for i in 0..quoted - 2 {
            src.push_str(&format!("        const A{i}: u8 = {i};\n"));
        }
        src.push_str("    }\n");
    }
    src.push_str("}\n");
    src
}

#[test]
fn a_function_over_80_is_over_its_ceiling() {
    let f = file(Kind::Library, &function(81, 0));
    let o = &overs(&[&f])[0];
    assert_eq!((o.lines, o.limit.ceiling), (81, Some(80)));
    assert!(o.over_ceiling());
    assert_eq!(o.what(), "function `f`");
}

#[test]
fn a_single_quote_may_be_longer() {
    let f = file(Kind::Library, &function(140, 125));
    let o = &overs(&[&f])[0];
    assert_eq!((o.lines, o.limit.ceiling), (140, Some(QUOTE_FUNCTION)));
    assert!(!o.over_ceiling());
    // 30 lines besides the quote!: an ordinary function.
    let f = file(Kind::Library, &function(140, 110));
    assert_eq!(overs(&[&f])[0].limit.ceiling, Some(FUNCTION.1));
}

#[test]
fn a_test_function_has_no_ceiling() {
    let f = file(Kind::Test, &function(300, 0));
    let o = &overs(&[&f])[0];
    assert_eq!(o.limit.ceiling, None);
    assert!(!o.over_ceiling());
    assert_eq!(o.what(), "test function `f`");
}
