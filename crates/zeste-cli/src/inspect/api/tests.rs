use super::super::tests::{column, database, table};
use super::serializers::serializers;
use super::*;

#[test]
fn the_api_of_a_plan() {
    let inspected = database();
    let mut plan = Plan::propose(&inspected);
    let api = plan.api.clone().unwrap();
    assert_eq!(api.rule, "superuser");
    // Read back as written.
    let text = plan.to_text("a test", &BTreeSet::new(), &[]);
    assert_eq!(Plan::parse(&text).unwrap(), plan);
    // A plan written before there was an API has none; made again, it
    // gets the one proposed.
    let old = Plan::parse(text.split("\n# The API").next().unwrap()).unwrap();
    assert_eq!(old.api, None);
    let (merged, _, _) = old.update(&plan);
    assert_eq!(merged.api, plan.api);
    // What is refused.
    plan.api.as_mut().unwrap().rule = "admins".to_owned();
    plan.api
        .as_mut()
        .unwrap()
        .skip
        .insert("catalog_nothing".to_owned(), "x".to_owned());
    let errors = plan
        .api
        .as_ref()
        .unwrap()
        .check(&plan, &inspected)
        .join("\n");
    assert!(errors.contains("`admins` is not a rule"), "{errors}");
    assert!(
        errors.contains("catalog_nothing: not a table modelled"),
        "{errors}"
    );
}

#[test]
fn serializers_of_a_table() {
    let inspected = database();
    let family = inspected.state.table("catalog_family").unwrap();
    let text = serializers(family, "Family", "catalog_models", &BTreeSet::new(), None).unwrap();
    assert!(
        text.contains(
            "#[zeste::serializer(model = Family, fields = all, mandatory(id), keys = columns)]\n\
             pub struct FamilyOut;"
        ),
        "{text}"
    );
    // Generated, keys not checked, and saying why.
    assert!(
        text.contains(
            "/// `tests/api.rs` writes rows whose targets it did not copy. Remove it to\n\
             /// answer a missing key with DRF's sentence rather than the database's.\n\
             #[zeste::input(model = Family, fields = all, keys = columns, fk = false)]\n\
             pub struct FamilyIn {"
        ),
        "{text}"
    );
    // A text as the database holds it; its length is the model's.
    assert!(
        text.contains(
            "pub struct FamilyIn {\n    #[input(allow_blank, keep_spaces)]\n    pub name: _,"
        ),
        "{text}"
    );
    assert!(text.contains("    pub r#type: _,"), "{text}");
}

#[test]
fn a_binary_column_named_in_the_input() {
    // `fields = all` leaves a `Bytes` column out of an input: inspect names
    // it, so that the round trip writes it back.
    let reservation = table(
        "booking_reservation",
        vec![column("id", "bigint"), column("signature", "bytea")],
    );
    let text = serializers(
        &reservation,
        "Reservation",
        "booking_models",
        &BTreeSet::new(),
        None,
    )
    .unwrap();
    assert!(
        text.contains(
            "pub struct ReservationIn {\n    \
             /// Binary: named, or an input from the model leaves it out.\n    \
             pub signature: _,\n}"
        ),
        "{text}"
    );
}
