//! The OpenAPI document: each form described.

use super::*;

#[tokio::test]
async fn the_document_describes_each_form() {
    let app = app();
    let document = app.openapi();
    let paths = &document["paths"];
    for path in [
        "/stations/{station}/notes",
        "/stations/{station}/notes/{id}",
        "/stations/{station}/notes/{id}/shout",
        "/stations/{station}/notes/count",
        "/regions/{region}/stations",
        "/regions/{region}/stations/{station}/notes/{id}",
        "/journeys/{journey}/reservations",
        "/passengers/{passenger}/reservations/{id}",
        "/trains/{train}/wagons",
    ] {
        assert!(paths.get(path).is_some(), "{path}");
    }
    // The parents' segments, typed as their keys (a prefixed one with its
    // pattern), before the operation's own.
    let list = &paths["/regions/{region}/stations/{station}/notes"]["get"];
    let parameters = list["parameters"].as_array().unwrap();
    assert_eq!(parameters[0]["name"], "region");
    assert_eq!(parameters[0]["in"], "path");
    assert_eq!(parameters[0]["schema"]["type"], "integer");
    assert_eq!(parameters[1]["name"], "station");
    assert_eq!(parameters[1]["schema"]["type"], "string");
    assert!(
        parameters[1]["schema"]["pattern"]
            .as_str()
            .unwrap()
            .contains("st_")
    );
    // The child's own tag; an id per form.
    assert_eq!(list["tags"], json!(["notes"]));
    assert_eq!(list["operationId"], "notes_in_region_station_list");
    assert_eq!(
        paths["/stations/{station}/notes"]["get"]["operationId"],
        "notes_station_list"
    );
    assert_eq!(paths["/notes"]["get"]["operationId"], "notes_list");
    let mut ids: Vec<&str> = paths
        .as_object()
        .unwrap()
        .values()
        .flat_map(|item| item.as_object().unwrap().values())
        .filter_map(|op| op["operationId"].as_str())
        .collect();
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count, "operation ids are unique");
    // A creation's body need not send the parent.
    let create = &paths["/stations/{station}/notes"]["post"];
    let body = create["requestBody"]["content"]["application/json"]["schema"]["$ref"]
        .as_str()
        .unwrap();
    assert!(body.ends_with("NoteIn_in_station"), "{body}");
    let reservations = &document["components"]["schemas"]["ReservationIn_in_journey"];
    assert!(
        !reservations["required"]
            .as_array()
            .unwrap()
            .contains(&json!("journey")),
        "{reservations}"
    );
    // The document served to a user keeps them by the child's rules.
    let documents = app.documents();
    let anonymous = documents.for_user(None);
    assert!(
        anonymous["paths"]
            .get("/stations/{station}/notes")
            .is_some()
    );
    // `zeste routes`.
    let routes = zeste::cli::routes(&app);
    assert!(
        routes.contains("/regions/{region}/stations/{station}/notes"),
        "{routes}"
    );
    assert!(
        app.route_table()
            .iter()
            .any(|(method, url, by)| *method == "GET"
                && url == "/trains/{train}/wagons"
                && by == "the resource `wagons` nested as `train` (list)"),
        "{:?}",
        app.route_table()
    );
    // Nothing for `check` to say.
    assert_eq!(app.route_problems(), Vec::<String>::new());
}
