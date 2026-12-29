use super::*;

#[test]
fn a_resource_has_what_it_can_less_what_it_removes() {
    let read_only = Operations::of(false, false);
    assert_eq!(read_only.names().collect::<Vec<_>>(), ["list", "retrieve"]);
    let areas = Operations::of(true, false).without(Operations::CREATE);
    assert_eq!(
        areas.names().collect::<Vec<_>>(),
        ["list", "retrieve", "update", "partial_update"]
    );
    assert_eq!(areas.allowed_beside(Operations::CREATE), ["GET"]);
    assert_eq!(
        areas.allowed_beside(Operations::DESTROY),
        ["GET", "PUT", "PATCH"]
    );
    assert_eq!(
        Operations::named("partial_update"),
        Some(Operations::PARTIAL_UPDATE)
    );
    assert_eq!(Operations::named("get_flags"), None);
}
