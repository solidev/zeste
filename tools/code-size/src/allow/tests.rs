//! Reading the allow-list.

use super::*;

#[test]
fn entries_are_read() {
    let text = "# a comment\n\n\
                crates/a/src/x.rs <Problem as Display>::fmt 86 # one match\n\
                crates/a/src/y.rs 600 #  a template, whole \n";
    let entries = parse(text).unwrap();
    assert_eq!(
        entries,
        [
            Allowed {
                at: 3,
                path: "crates/a/src/x.rs".into(),
                function: Some("<Problem as Display>::fmt".into()),
                max: 86,
                reason: "one match".into(),
            },
            Allowed {
                at: 4,
                path: "crates/a/src/y.rs".into(),
                function: None,
                max: 600,
                reason: "a template, whole".into(),
            },
        ]
    );
}

#[test]
fn an_entry_says_why_and_how_long() {
    assert!(
        parse("crates/a/src/x.rs f 86\n")
            .unwrap_err()
            .starts_with("1: no reason")
    );
    assert!(
        parse("crates/a/src/x.rs f # why\n")
            .unwrap_err()
            .contains("not a number")
    );
    assert!(parse("\n86 # why\n").unwrap_err().starts_with("2: no path"));
}
