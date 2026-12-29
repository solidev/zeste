use super::*;

#[test]
fn checked_as_browsers_would() {
    assert!(Cors::any().credentials(true).check().is_err());
    assert!(
        Cors::origins(["https://a.example"])
            .credentials(true)
            .check()
            .is_ok()
    );
    assert!(Cors::origins(["https://a.example/"]).check().is_err());
    assert!(Cors::origins(["a.example"]).check().is_err());
    assert!(!Cors::default().is_on());
}

#[test]
fn headers_added_to_the_defaults_once() {
    let cors = Cors::any().allow_headers(["X-Route-Url", "authorization"]);
    assert_eq!(cors.allow_headers.len(), ALLOW_HEADERS.len() + 1);
    assert!(cors.allow_headers.contains(&"x-route-url".to_owned()));
}
