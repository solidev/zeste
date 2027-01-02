//! Field groups: fields written once, included in several structs.

use zeste::FilterSet;
use zeste::api::QueryParams;
use zeste::prelude::*;

use super::{request, sql};

zeste::field_group! {
    /// Who wrote a row, and how it is marked.
    tracked {
        pub created_by: Option<i64>,
        #[column(max_length = 30)]
        pub flags: Vec<String>,
    }
}

zeste::field_group! {
    placed {
        #[column(max_length = 100)]
        pub city: String,
    }
}

// `Root` is given by each filterset that includes the group.
zeste::field_group! {
    place_filters {
        #[filter(path = Root::city())]
        city: Option<String>,
        #[filter(path = Root::flags(), lookup = contains)]
        flags: Option<Vec<String>>,
    }
}

#[zeste::with_fields(tracked, placed)]
#[derive(Debug, Clone, Model)]
#[model(table = "shelf")]
struct Shelf {
    id: i64,
    #[column(max_length = 50)]
    name: String,
}

#[zeste::with_fields(placed, tracked)]
#[derive(Debug, Clone, Model)]
#[model(table = "room")]
struct Room {
    id: i64,
}

#[zeste::with_fields(place_filters(Root = Shelf))]
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Shelf)]
struct ShelfFilters {
    #[filter(path = Shelf::name())]
    name: Option<String>,
}

#[zeste::with_fields(place_filters(Root = Room))]
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Room)]
struct RoomFilters {}

#[test]
fn a_group_adds_its_fields_after_the_struct_s_own() {
    // For the derive they are fields like the others: columns, typed
    // paths, the struct itself.
    assert_eq!(
        Shelf::COLUMNS,
        ["id", "name", "created_by", "flags", "city"]
    );
    assert_eq!(Room::COLUMNS, ["id", "city", "created_by", "flags"]);
    let shelf = Shelf {
        id: 1,
        name: "A".to_owned(),
        created_by: None,
        flags: vec![],
        city: "Lyon".to_owned(),
    };
    assert_eq!(shelf.city, "Lyon");
    let q = Query::<Room>::new().filter(Room::city().eq("Lyon") & Room::flags().contains(["a"]));
    assert!(sql(q).contains(r#""t0"."city" = $1"#));
}

#[test]
fn a_group_of_filters_is_written_for_any_model() {
    let params = QueryParams::parse("city=Lyon&flags=bio&name=A");
    let mut parser = zeste::__private::raw_parser(&params);
    let filters = ShelfFilters::parse(&mut parser);
    parser.finish().unwrap();
    let shelves = sql(filters.apply(Query::new(), &params, &request(None)));
    assert!(shelves.contains(r#"FROM "shelf""#) && shelves.contains(r#""t0"."city" ="#));
    assert!(shelves.contains(r#""t0"."name" ="#), "{shelves}");

    let mut parser = zeste::__private::raw_parser(&params);
    let filters = RoomFilters::parse(&mut parser);
    let rooms = sql(filters.apply(Query::new(), &params, &request(None)));
    assert!(rooms.contains(r#"FROM "room""#) && rooms.contains(r#""t0"."city" ="#));
}
