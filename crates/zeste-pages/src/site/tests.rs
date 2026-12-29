use crate::routing::{decode, encode, matches};

#[test]
fn a_path_matches_a_pattern() {
    let parts = |p: &'static str| p.split('/').filter(|x| !x.is_empty()).collect::<Vec<_>>();
    assert_eq!(
        matches(
            "/en/cosmetic-ingredient/{slug}",
            &parts("/en/cosmetic-ingredient/talc%20fin")
        ),
        Some(vec![("slug".to_owned(), "talc fin".to_owned())])
    );
    assert_eq!(matches("/", &parts("/")), Some(vec![]));
    assert_eq!(matches("/en/", &parts("/en")), Some(vec![]));
    assert_eq!(matches("/a/{x}", &parts("/a")), None);
    assert_eq!(matches("/a/b", &parts("/a/c")), None);
    assert_eq!(decode("%E9t%C3%A9"), None);
    assert_eq!(decode("%C3%A9t%C3%A9").as_deref(), Some("été"));
    assert_eq!(decode("100%"), None);
    assert_eq!(encode("talc fin/é"), "talc%20fin%2F%C3%A9");
}

#[test]
fn a_fixed_part_is_more_specific_than_a_segment() {
    use crate::routing::specificity;
    assert!(specificity("/pain/nouveau") > specificity("/pain/{slug}"));
    assert!(specificity("/a/{x}/b") > specificity("/{y}/c/d"));
}

#[test]
fn a_page_meets_a_route() {
    use crate::routing::overlap;
    assert!(overlap("/static/logo", "/static/{*rest}"));
    assert!(overlap("/static", "/static/{*rest}"));
    assert!(overlap("/api/{slug}", "/api/{id}"));
    assert!(overlap("/api/trains", "/api/{id}"));
    assert!(!overlap("/api/trains/{id}/x", "/api/trains/{id}"));
    assert!(!overlap("/pain/{slug}", "/api/{id}"));
    assert!(!overlap("/", "/static/{*rest}"));
}

#[test]
fn a_path_in_its_canonical_form() {
    use crate::routing::canonical;
    use zeste::api::TrailingSlash;
    assert_eq!(canonical(&["a", "b"], TrailingSlash::Never), "/a/b");
    assert_eq!(canonical(&["a", "b"], TrailingSlash::Always), "/a/b/");
    assert_eq!(canonical(&[], TrailingSlash::Always), "/");
}
