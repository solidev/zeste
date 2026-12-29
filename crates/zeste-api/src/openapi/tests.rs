use super::text::summarized;

#[test]
fn a_summary_is_the_first_sentence() {
    assert_eq!(
        summarized("How many there are.\n\n`cached`: it reads one table."),
        (
            Some("How many there are".to_owned()),
            "`cached`: it reads one table.".to_owned()
        )
    );
    // The lines of the first paragraph joined; a period in code kept.
    assert_eq!(
        summarized("The stations as `a.b` on\na map. The rest.\n\nMore."),
        (
            Some("The stations as `a.b` on a map".to_owned()),
            "The rest.\n\nMore.".to_owned()
        )
    );
    assert_eq!(summarized("  "), (None, String::new()));
    assert_eq!(
        summarized("One line"),
        (Some("One line".to_owned()), String::new())
    );
}
