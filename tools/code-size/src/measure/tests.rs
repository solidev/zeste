use super::*;

#[test]
fn comments_and_strings_do_not_count() {
    let src = r#"//! The file.

/// A function.
pub fn f() -> String {
    // a comment
    format!("{} {{", 1)
}

pub struct S;

#[cfg(test)]
mod tests {
    #[test]
    fn t() {}
}
"#;
    let m = measure(src).unwrap();
    assert_eq!(m.code, 4);
    assert_eq!(m.test, 5);
    assert!(m.inner_doc);
    assert_eq!(m.pub_items, 2);
    assert_eq!(m.undocumented, ["struct S"]);
    let f = &m.functions[0];
    assert_eq!(
        (f.name.as_str(), f.line, f.code, f.in_test),
        ("f", 4, 3, false)
    );
    assert!(m.functions[1].in_test);
}

#[test]
fn methods_are_named_by_their_impl() {
    let src = "struct A;\nimpl A {\n    pub fn new() -> A {\n        A\n    }\n}\nimpl Clone for A {\n    fn clone(&self) -> A {\n        A\n    }\n}\n";
    let m = measure(src).unwrap();
    let names: Vec<_> = m.functions.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["A::new", "<A as Clone>::clone"]);
    assert_eq!(m.undocumented, ["fn A::new"]);
}

#[test]
fn a_multiline_string_counts_each_line() {
    let m = measure("const SQL: &str = \"\nSELECT 1\n\";\n").unwrap();
    assert_eq!(m.code, 3);
}
