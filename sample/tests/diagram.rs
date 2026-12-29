//! `zeste diagram` on the railway: each format, frozen here. The book
//! draws the sample's models from the D2 one (book/queries-project/run.sh).

use zeste::diagram::{Columns, Diagram, Format};

/// The railway's own domains: not the plugins'.
const DOMAINS: [&str; 5] = ["network", "accounts", "fleet", "timetable", "booking"];

fn draw(diagram: Diagram) -> String {
    diagram.draw(&sample::app()).unwrap()
}

#[test]
fn every_format() {
    for (name, format) in [
        ("d2", Format::D2),
        ("mermaid", Format::Mermaid),
        ("dot", Format::Dot),
        ("plantuml", Format::PlantUml),
    ] {
        let source = draw(
            Diagram::new(format)
                .domains(&DOMAINS)
                .columns(Columns::Keys)
                .on_delete(true)
                .group(true),
        );
        insta::assert_snapshot!(format!("diagram_{name}"), source);
    }
}

#[test]
fn one_domain_with_its_columns_and_types() {
    let source = draw(Diagram::new(Format::D2).domains(&["network"]).types(true));
    insta::assert_snapshot!("diagram_network_types", source);
}

#[test]
fn what_the_relations_say() {
    let source = draw(
        Diagram::new(Format::D2)
            .domains(&DOMAINS)
            .columns(Columns::None),
    );
    // A key of the model's own, and its name back given by the target's
    // #[reverse(..)].
    assert!(source.contains("\"network_station\" -> \"network_region\": \"region (stations)\""));
    // A key whose relation is declared apart (zeste::relations!): dashed.
    let declared = "\"network_station\" -> \"accounts_user\": \"manager (managed_stations)\" {\n  \
                    source-arrowhead.shape: cf-many\n  target-arrowhead.shape: cf-one\n  \
                    style.stroke-dash: 5\n}";
    assert!(source.contains(declared), "{source}");
    // A many-to-many, through its link table.
    assert!(source.contains(
        "\"accounts_user\" -> \"accounts_group\": \"groups, through accounts_user_groups\""
    ));
}

#[test]
fn restricted_and_excluded() {
    let source = draw(
        Diagram::new(Format::Mermaid)
            .tables(&["timetable_journey"])
            .exclude(&["departures", "timetable_journey.destination_id", "fk"]),
    );
    // Every key is excluded by its kind: the journey alone.
    assert!(!source.contains("--"), "{source}");
    let source = draw(
        Diagram::new(Format::Mermaid)
            .tables(&["timetable_journey"])
            .columns(Columns::None)
            .exclude(&["departures", "timetable_journey.destination_id"]),
    );
    assert!(source.contains("timetable_journey }o--|| fleet_train : \"train (journeys)\""));
    assert!(!source.contains("origin"), "{source}");
    assert!(!source.contains("destination"), "{source}");
    // The tables outside, named by the keys that point to them.
    assert!(source.contains("fleet_driver"));
}

#[test]
fn a_name_that_is_not_there() {
    let app = sample::app();
    let error = Diagram::new(Format::D2)
        .domains(&["netwrk"])
        .draw(&app)
        .unwrap_err();
    assert!(error.starts_with("no domain is named `netwrk`: the domains are network, "));
    let error = Diagram::new(Format::D2)
        .tables(&["station"])
        .draw(&app)
        .unwrap_err();
    assert!(error.starts_with("no model has the table `station`"));
}
