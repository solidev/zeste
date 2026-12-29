use super::split_terms;

#[test]
fn terms_as_drf_splits_them() {
    assert_eq!(split_terms("carotte  bio"), ["carotte", "bio"]);
    assert_eq!(split_terms("a,b, c"), ["a", "b", "c"]);
    assert_eq!(split_terms("\"La Porée\" poireau"), ["La Porée", "poireau"]);
    // Quoted, but not the whole piece: split on commas, quotes kept (as DRF).
    assert_eq!(
        split_terms("'pomme, poire',fruit"),
        ["'pomme", "poire'", "fruit"]
    );
    assert_eq!(split_terms("\"dit \\\"oui\\\"\""), ["dit \"oui\""]);
    assert_eq!(split_terms("x\0y"), ["xy"]);
    assert!(split_terms(" , ").is_empty());
}
