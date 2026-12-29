//! Relations declared apart from their models (`zeste::relations!`,
//! `#[derive(zeste::Relation)]`): by a crate that sees two models whose
//! crates do not see each other. Their paths, taken wherever a path is
//! (queries, filters, orderings, searches, serializers, rows), and the
//! check of the application's schema that counts them; read back from
//! PostgreSQL when there is one.

#![allow(dead_code)]

use zeste::prelude::*;

/// A crate of places: it sees nothing of the structures.
pub mod places {
    use zeste::prelude::*;

    #[derive(Debug, Clone, Model)]
    #[model(table = "rel_location", prefix = "loc")]
    pub struct Location {
        pub id: LocationId,
        pub city: String,
        pub postcode: Option<String>,
    }
}

/// A crate of structures: it sees nothing of the places, and points to
/// them by their table's name.
pub mod structures {
    use zeste::prelude::*;

    #[derive(Debug, Clone, Model)]
    #[model(table = "rel_resto")]
    pub struct Resto {
        pub id: RestoId,
        pub name: String,
        #[fk(table = "rel_location", prefix = "loc", on_delete = set_null)]
        pub location_id: Option<zeste::table_key!("rel_location")>,
    }

    #[derive(Debug, Clone, Model)]
    #[model(table = "rel_depot")]
    pub struct Depot {
        pub id: DepotId,
        pub code: String,
        #[fk(table = "rel_location", prefix = "loc", on_delete = cascade)]
        pub location_id: zeste::table_key!("rel_location"),
    }
}

/// A crate that sees both: it declares their relations, in both
/// spellings.
pub mod shared {
    use super::places::Location;
    use super::structures::{Depot, Resto};

    zeste::relations! {
        /// The resto's location.
        Resto.location_id -> Location as location,
            /// The restos at a location.
            back restos;
    }

    /// The depot's place.
    #[derive(zeste::Relation)]
    #[relation(from = Depot, key = location_id, to = Location, name = place, back = depots)]
    pub struct DepotPlaceRelation;

    /// Every relation declared here, for the application.
    pub fn all() -> Vec<zeste::schema::Relation> {
        let mut all = relations();
        all.push(DepotPlaceRelation::declared());
        all
    }
}

use places::{Location, LocationPath};
use shared::*;
use structures::{Depot, DepotPath, Resto, RestoPath};

fn sql<M: Model, Out>(q: Query<M, Out>) -> String {
    q.to_sql().expect("renders").to_string()
}

#[test]
fn the_paths_are_typed_by_the_key() {
    // A nullable key: a nullable path; a key always there: not.
    let _: LocationPath<Null> = Resto::location();
    let _: LocationPath<NotNull> = Depot::place();
    // Back: the rows that hold the key, many.
    let _: RestoPath<Many> = Location::restos();
    let _: DepotPath<Many> = Location::depots();
    // Along a path: what was already null stays so, many stays many.
    let _: RestoPath<Many> = Depot::place().restos();
    let _: LocationPath<Many> = Location::restos().location();
}

#[test]
fn a_query_joins_once() {
    let q = Query::<Resto>::new()
        .filter(Resto::location().city().eq("Brest"))
        .select((
            Resto::name(),
            Resto::location().city(),
            Resto::location().postcode(),
        ))
        .order_by([Resto::location().city().asc()]);
    let text = sql(q);
    // One join for the three columns: no sub-query. Filtered on the
    // location, the rows without one are out: an inner join.
    assert_eq!(text.matches("JOIN").count(), 1, "{text}");
    assert!(
        text.contains(
            r#"INNER JOIN "rel_location" AS "location" ON "location"."id" = "t0"."location_id""#
        ),
        "{text}"
    );
    assert_eq!(text.matches("SELECT").count(), 1, "{text}");
    // Read only, through a nullable key: a left join.
    let text = sql(Query::<Resto>::new().select((Resto::name(), Resto::location().city())));
    assert!(text.contains(r#"LEFT JOIN "rel_location""#), "{text}");

    // A key always there: an inner join.
    let text = sql(Query::<Depot>::new().filter(Depot::place().city().eq("Brest")));
    assert!(text.contains(r#"JOIN "rel_location""#), "{text}");
    assert!(!text.contains("LEFT JOIN"), "{text}");
}

#[test]
fn the_other_way_is_a_relation_to_many() {
    let q = Query::<Location>::new()
        .filter(Location::restos().any(|r| r.name().icontains("crêpe")))
        .select((Location::city(), Location::restos().count()));
    let text = sql(q);
    assert!(text.contains("EXISTS"), "{text}");
    assert!(text.contains("COUNT(*)"), "{text}");
    // Further along: the restos at the place of a depot.
    let q = Query::<Depot>::new().filter(Depot::place().restos().any(|r| r.name().eq("Ty Breiz")));
    assert!(sql(q).contains(r#""location_id""#));
}

/// A filter, an ordering and a search through the relation.
mod api {
    use zeste::api::{Ctx, QueryParams};
    use zeste::prelude::*;
    use zeste::{FilterSet, Resource, Serializer};

    use super::shared::*;
    use super::structures::Resto;

    #[derive(Debug, Default, FilterSet)]
    #[filterset(model = Resto)]
    pub struct RestoFilters {
        #[filter(path = Resto::location().city(), lookup = icontains)]
        pub city: Option<String>,
        #[filter(path = Resto::location().postcode())]
        pub postcode: Option<String>,
    }

    #[derive(Debug, Clone, Serializer)]
    #[serializer(model = Resto)]
    pub struct RestoOut {
        pub id: Option<RestoId>,
        pub name: Option<String>,
        #[annotated(expr = Resto::location().city(), on_request)]
        pub city: Option<Option<String>>,
    }

    #[derive(Resource)]
    #[resource(model = Resto, path = "restos", out = RestoOut, filters = RestoFilters)]
    #[rule(anyone)]
    #[search(Resto::name())]
    #[search(Resto::location().city())]
    #[ordering(by(name, city = Resto::location().city()), default("city"))]
    pub struct RestoResource;

    use super::structures::RestoId;

    fn ctx() -> Ctx {
        let db = zeste::db::Db::connect("postgres://nobody@127.0.0.1:1/none").expect("a pool");
        Ctx::new(db, None)
    }

    #[test]
    fn filters_orderings_and_searches_take_the_paths() {
        let params = QueryParams::parse("city=brest&postcode=29200");
        let mut parser = zeste::__private::raw_parser(&params);
        let filters = RestoFilters::parse(&mut parser);
        parser.finish().unwrap();
        let text = super::sql(filters.apply(Query::new(), &params, &ctx()));
        assert!(text.contains(r#"JOIN "rel_location""#), "{text}");
        assert_eq!(text.matches("JOIN").count(), 1, "{text}");

        let ordering = RestoResource::ordering();
        let names: Vec<&str> = ordering.fields.iter().map(|f| f.name).collect();
        assert_eq!(names, ["name", "city"]);
        assert_eq!(RestoResource::search().len(), 2);
    }
}

/// A row read through the relation: a column of the target, the target
/// nested.
#[derive(Debug, Row)]
#[row(of = Location)]
pub struct Place {
    pub id: places::LocationId,
    pub city: String,
}

#[derive(Debug, Row)]
#[row(of = Resto)]
pub struct RestoLine {
    pub name: String,
    #[row(from = location.city)]
    pub city: Option<String>,
    #[row(nested = location)]
    pub place: Option<Place>,
    #[row(expr = |r| r.location().restos().rows().count())]
    pub neighbours: i64,
}

#[derive(Debug, Row)]
#[row(of = Depot)]
pub struct DepotLine {
    pub code: String,
    #[row(from = place.city)]
    pub city: String,
}

#[test]
fn a_row_reads_through_the_relation() {
    let text = sql(Query::<Resto>::new().select(RestoLine::columns()));
    assert!(text.contains(r#"LEFT JOIN "rel_location""#), "{text}");
}

/// The check of the schema, with the relations the application lists.
mod check {
    use zeste::schema::{Problem, Relation, Table, lint};

    use super::places::Location;
    use super::shared;
    use super::structures::{Depot, Resto};

    fn tables() -> Vec<Table> {
        vec![
            Table::of::<Location>(),
            Table::of::<Resto>(),
            Table::of::<Depot>(),
        ]
    }

    #[test]
    fn listed_relations_follow_their_keys() {
        assert_eq!(lint(&tables(), &shared::all()), []);
        let resto = shared::RestoLocationRelation::declared();
        assert_eq!(
            resto,
            Relation {
                declared_by: "Resto.location_id -> Location",
                table: "rel_resto",
                column: "location_id",
                target: "rel_location",
                name: "location",
                back: Some("restos"),
            }
        );
    }

    #[test]
    fn a_relation_not_listed_is_a_key_not_followed() {
        let problems = lint(&tables(), &shared::relations());
        assert_eq!(
            problems,
            [Problem::NoRelation {
                table: "rel_depot",
                column: "location_id",
                target: "rel_location",
            }]
        );
        assert_eq!(
            problems[0].to_string(),
            "rel_depot.location_id points to `rel_location` by its name, and no relation \
             follows it: declare it where both models are seen (`zeste::relations! { <model of \
             rel_depot>.location_id -> <model of rel_location> as …, back …; }`), and list it \
             in `app()`, `.relations(…)`; or say that no relation follows it, #[fk(table = \
             \"rel_location\", unfollowed)]"
        );
    }

    #[test]
    fn a_key_followed_twice_is_reported() {
        let mut twice = shared::all();
        twice.push(Relation {
            declared_by: "Resto.location_id -> Location (again)",
            name: "place",
            ..shared::RestoLocationRelation::declared()
        });
        let problems = lint(&tables(), &twice);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(
            problems[0].to_string(),
            "rel_resto.location_id is followed by two relations, `Resto.location_id -> \
             Location` and `Resto.location_id -> Location (again)`: declare one"
        );
    }

    /// The same resto, its key still said `unfollowed`.
    #[derive(Debug, Clone, zeste::Model)]
    #[model(table = "rel_resto")]
    struct OldResto {
        id: i64,
        #[fk(table = "rel_location", prefix = "loc", unfollowed)]
        location_id: Option<zeste::table_key!("rel_location")>,
    }

    #[test]
    fn a_key_said_unfollowed_and_followed_is_reported() {
        let tables = [
            Table::of::<Location>(),
            Table::of::<OldResto>(),
            Table::of::<Depot>(),
        ];
        let problems = lint(&tables, &shared::all());
        assert_eq!(
            problems.iter().map(ToString::to_string).collect::<Vec<_>>(),
            [
                "rel_resto.location_id says `unfollowed`, and the relation `Resto.location_id \
                 -> Location` follows it: remove `unfollowed`"
            ]
        );
        // Without the relation, `unfollowed` is what it says.
        assert_eq!(lint(&tables, &[shared::DepotPlaceRelation::declared()]), []);
    }

    /// The location, giving itself the restos back with `#[reverse]`.
    #[derive(Debug, Clone, zeste::Model)]
    #[model(table = "rel_location", prefix = "loc")]
    #[reverse(name = restos, model = Resto, fk = "location_id")]
    struct ReverseLocation {
        id: ReverseLocationId,
    }

    #[test]
    fn a_reverse_of_a_key_by_table_is_the_relation_s_back() {
        let tables = [
            Table::of::<ReverseLocation>(),
            Table::of::<Resto>(),
            Table::of::<Depot>(),
        ];
        assert_eq!(
            lint(&tables, &shared::all())
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            [
                "the relation `restos` of `rel_location` is declared on rel_resto.location_id: \
                 that key is declared by its table: the relation back is the `back` of the \
                 relation that follows it (zeste::relations!)"
            ]
        );
    }

    #[test]
    fn a_relation_of_a_model_not_listed_is_reported() {
        let problems = lint(
            &[Table::of::<Location>(), Table::of::<Depot>()],
            &shared::all(),
        );
        assert!(
            matches!(
                problems[..],
                [Problem::RelationKey {
                    relation: "Resto.location_id -> Location",
                    ..
                }]
            ),
            "{problems:?}"
        );
        assert_eq!(
            problems[0].to_string(),
            "the relation `Resto.location_id -> Location` is listed, and no model of the \
             application has its table: list the domain of its model (`.models(…)`)"
        );
    }
}

#[tokio::test]
async fn read_back() {
    let Some(url) = zeste::db::testing::database_url() else {
        return;
    };
    let db = Db::connect_fresh_schema(&url, "zeste_relations")
        .await
        .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Location>(),
        zeste::schema::Table::of::<Resto>(),
        zeste::schema::Table::of::<Depot>(),
    ]))
    .await
    .unwrap();
    db.batch_execute(
        "INSERT INTO rel_location (id, city, postcode) VALUES (1, 'Brest', '29200'), (2, 'Quimper', NULL);
         INSERT INTO rel_resto (id, name, location_id) VALUES (10, 'Ty Breiz', 1), (11, 'Kreiz', 1), (12, 'Nowhere', NULL);
         INSERT INTO rel_depot (id, code, location_id) VALUES (20, 'q1', 2);",
    )
    .await
    .unwrap();

    let lines = db
        .rows(
            &Query::<Resto>::new()
                .select(RestoLine::columns())
                .order_by([Resto::id().asc()]),
        )
        .await
        .unwrap();
    assert_eq!(lines[0].city.as_deref(), Some("Brest"));
    assert_eq!(
        lines[0].place.as_ref().map(|p| p.city.as_str()),
        Some("Brest")
    );
    assert_eq!(lines[0].neighbours, 2);
    assert_eq!(
        (lines[2].city.as_deref(), lines[2].place.is_none()),
        (None, true)
    );

    let depots = db
        .rows(&Query::<Depot>::new().select(DepotLine::columns()))
        .await
        .unwrap();
    assert_eq!(depots[0].city, "Quimper");

    // The other way: the locations with restos, counted.
    let counted: Vec<(String, i64)> = db
        .rows(
            &Query::<Location>::new()
                .filter(Location::restos().any(|r| r.name().icontains("breiz")))
                .select((Location::city(), Location::restos().rows().count())),
        )
        .await
        .unwrap();
    assert_eq!(counted, [("Brest".to_owned(), 2)]);
}
