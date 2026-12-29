//! What `zeste check` says of a cursor that cannot follow its ordering.

use super::*;

/// Places, ordered by how many events they have: an aggregate, which a
/// cursor cannot follow; the application's default makes it a cursor's.
#[derive(Resource)]
#[resource(model = Place, path = "places", out = PlaceOut)]
#[rule(anyone)]
#[ordering(by(name, events = Place::events().count()), default("name"))]
pub struct PlaceResource;

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Place)]
pub struct PlaceOut {
    pub id: Option<i64>,
}

/// By name, which no index of the table starts with.
#[derive(Resource)]
#[resource(model = Event, path = "by_name", out = EventOut, pagination = cursor)]
#[rule(anyone)]
#[ordering(by(name), default("name"))]
pub struct EventByName;

#[test]
fn check_says_what_a_cursor_cannot_follow() {
    let tables = vec![
        zeste::schema::Table::of::<Place>(),
        zeste::schema::Table::of::<Event>(),
        zeste::schema::Table::of::<Parcel>(),
    ];
    let app = Application::new("Check", "1")
        .models(zeste::db::migrations::Domain::new(
            "paging", "/nowhere", tables,
        ))
        .pagination(Pagination::Cursor)
        .count(Count::Estimate)
        .api(
            zeste::api::Api::new("paging")
                .resource::<PlaceResource>()
                .resource::<EventByName>()
                .resource::<EventCursor>()
                .resource::<EventPages>()
                .resource::<ParcelTagged>(),
        );
    let (problems, warnings) = app.pagination_problems();
    assert_eq!(
        problems,
        [
            "/places: the ordering name `events` orders by an aggregate, and the list is paginated \
          by a cursor, which follows columns: order it by columns, or paginate it by pages or by \
          limit and offset",
            // Its type as the derive probed it.
            "/tagged: the ordering name `tags` orders by `tags`, of type `Vec<String>`, and the \
             list is paginated by a cursor, which cannot hold it (it holds integers, numbers, \
             numerics, booleans, texts, choices, enums, dates, timestamps, times, intervals, uuids): order it by \
             another column, or paginate it by pages or by limit and offset",
            // An `OrderItem` by hand: its column's SQL type.
            "/tagged: the ordering name `data` orders by `data`, of type `jsonb`, and the list is \
             paginated by a cursor, which cannot hold it (it holds integers, numbers, numerics, \
             booleans, texts, choices, enums, dates, timestamps, times, intervals, uuids): order it by another \
             column, or paginate it by pages or by limit and offset",
        ]
    );
    assert_eq!(
        warnings,
        [
            "/places: a cursor follows `name`, and no index of `paging_place` starts with (name): \
             each page reads and sorts every row the filters keep. Add `#[index(on(name, id))]` to \
             its model",
            "/by_name: a cursor follows `name`, and no index of `paging_event` starts with (name): \
             each page reads and sorts every row the filters keep. Add `#[index(on(name, id))]` to \
             its model",
            "/events: a cursor follows `-day,name`, and no index of `paging_event` starts with \
             (day, name): each page reads and sorts every row the filters keep. Add \
             `#[index(on(day, name, id))]` to its model",
        ]
    );
    // `EventPages` says pages: the application's default is not its own.
    assert!(!warnings.iter().any(|w| w.starts_with("/pages")));
    assert!(
        zeste::testing::problems(&app)
            .iter()
            .any(|p| p.starts_with("/places"))
    );
}
