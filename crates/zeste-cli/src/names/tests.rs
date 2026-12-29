use super::*;

#[test]
fn names() {
    assert_eq!(snake("RailCar"), "rail_car");
    assert_eq!(plural("rail_car"), "rail_cars");
    assert_eq!(plural("category"), "categories");
    assert_eq!(plural("bus"), "buses");
    assert_eq!(plural("journey"), "journeys");
    assert_eq!(ident("fleet-models"), "fleet_models");
    assert_eq!(title("railway-app"), "Railway app");
    assert!(check_domain("fleet").is_ok());
    assert!(check_domain("Fleet").is_err());
    assert!(check_model("Train").is_ok());
    assert!(check_model("train").is_err());
}
