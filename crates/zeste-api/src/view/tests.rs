use super::*;

#[test]
fn a_segment_that_does_not_parse_names_nothing() {
    let segments = Segments::new(vec![("line".into(), "12".into())]);
    assert_eq!(segments.read::<i64>("line").ok(), Some(12));
    assert!(matches!(segments.read::<i64>("line"), Ok(12)));
    assert!(matches!(
        segments.read::<i32>("other"),
        Err(ApiError::NotFound)
    ));
    let segments = Segments::new(vec![("line".into(), "twelve".into())]);
    assert!(matches!(
        segments.read::<i64>("line"),
        Err(ApiError::NotFound)
    ));
}

#[test]
fn names_of_a_path() {
    assert_eq!(segment_names("lines/{line}/delays/{day}"), ["line", "day"]);
    assert!(segment_names("dashboard").is_empty());
    assert!(contains_all(&["b", "a"], &["a"]));
    assert!(contains_all(&["a"], &[]));
    assert!(!contains_all(&["a"], &["a", "c"]));
}

#[test]
fn a_date_in_a_path_has_its_format() {
    use jiff::civil::Date;
    let segments = Segments::new(vec![
        ("day".into(), "2026-01-02".into()),
        ("guessed".into(), "20260102".into()),
    ]);
    assert!(segments.read::<Date>("day").is_ok());
    let refused = segments.read::<Date>("guessed");
    assert!(matches!(refused, Err(ApiError::NotFound)));
}
