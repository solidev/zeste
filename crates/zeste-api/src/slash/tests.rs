use super::TrailingSlash;

#[test]
fn the_forms() {
    assert_eq!(TrailingSlash::Never.apply("/stations"), "/stations");
    assert_eq!(TrailingSlash::Always.apply("/stations"), "/stations/");
    assert_eq!(TrailingSlash::Always.apply("/s/{id}"), "/s/{id}/");
    assert_eq!(TrailingSlash::Always.apply("/"), "/");
    assert_eq!(TrailingSlash::canonical("/stations/"), "/stations");
    assert_eq!(TrailingSlash::canonical("/"), "/");
    assert!(TrailingSlash::Always.fits("/docs/network/"));
    assert!(!TrailingSlash::Always.fits("/docs/network"));
    assert!(TrailingSlash::Never.fits("/docs/network"));
    assert!(!TrailingSlash::Never.fits("/docs/network/"));
}
