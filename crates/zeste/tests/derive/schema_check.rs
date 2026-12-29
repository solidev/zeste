//! The check of a whole schema: what no crate can see alone.

use zeste::prelude::*;
use zeste::schema::{Problem, Table, lint};

/// A room, and the relation along the shelves' key to it, declared
/// apart.
#[derive(Debug, Clone, Model)]
#[model(table = "room")]
struct Room {
    id: i64,
}

#[derive(zeste::Relation)]
#[relation(from = Shelf, key = room_id, to = Room, name = room, back = shelves)]
struct ShelfRoomRelation;

#[derive(Debug, Clone, Model)]
#[model(table = "shelf")]
struct Shelf {
    id: i64,
    #[fk(table = "room", on_delete = set_null)]
    room_id: Option<i64>,
    /// A table the application has no model of: said so.
    #[fk(table = "legacy_building", external)]
    building_id: Option<i64>,
}

/// The problems of these tables, with the relations declared apart
/// whose models they have, as an application lists them.
fn messages(tables: &[Table]) -> Vec<String> {
    let all = [ShelfRoomRelation::declared(), BulbRoomRelation::declared()];
    let mut relations: Vec<_> = all
        .into_iter()
        .filter(|r| tables.iter().any(|t| t.name == r.table))
        .collect();
    if tables.iter().any(|t| t.name == "lamp") {
        relations = relations_of_prefixed();
    }
    lint(tables, &relations)
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_schema_that_holds_together_has_no_problem() {
    assert_eq!(
        messages(&[Table::of::<Room>(), Table::of::<Shelf>()]),
        [""; 0]
    );
}

/// Rooms whose keys are sent as `room_…`, and two keys to them by the
/// table's name: one says the prefix, one does not.
#[derive(Debug, Clone, Model)]
#[model(table = "room", prefix = "room")]
struct PrefixedRoom {
    id: i64,
}

/// In a module of its own, as a crate's: `relations()` is its list.
mod prefixed {
    use super::{Lamp, PrefixedRoom, PrefixedShelf};

    zeste::relations! {
        PrefixedShelf.room_id -> PrefixedRoom as room;
        Lamp.room_id -> PrefixedRoom as room;
    }
}
use prefixed::relations as relations_of_prefixed;

#[derive(Debug, Clone, Model)]
#[model(table = "shelf")]
struct PrefixedShelf {
    id: i64,
    #[fk(table = "room", prefix = "room", on_delete = set_null)]
    room_id: Option<i64>,
}

#[derive(Debug, Clone, Model)]
#[model(table = "lamp", prefix = "room")]
struct Lamp {
    id: i64,
    #[fk(table = "room", on_delete = set_null)]
    room_id: Option<i64>,
}

#[test]
fn prefixes_are_one_model_s_and_keys_by_name_say_them() {
    assert_eq!(
        messages(&[
            Table::of::<PrefixedRoom>(),
            Table::of::<PrefixedShelf>(),
            Table::of::<Lamp>()
        ]),
        [
            "`room` and `lamp` both have the prefix `room`: a client could not tell their \
                 keys apart; give each model its own",
            "lamp.room_id points to `room`, whose keys are sent as `room_…`: say it, \
                 #[fk(table = \"room\", prefix = \"room\")]",
        ]
    );
    // The key that says it sends it, and its path carries it.
    assert_eq!(PrefixedShelf::room_id().prefix(), Some("room"));
    assert_eq!(PrefixedRoom::id().prefix(), Some("room"));
    assert_eq!(Shelf::room_id().prefix(), None);
}

#[test]
fn a_key_by_name_that_nobody_follows_is_reported() {
    // The relation is declared, and the application does not list it.
    let problems = lint(&[Table::of::<Room>(), Table::of::<Shelf>()], &[]);
    assert_eq!(
        problems,
        [Problem::NoRelation {
            table: "shelf",
            column: "room_id",
            target: "room",
        }]
    );
    // The message says what to write, and where.
    assert_eq!(
        problems[0].to_string(),
        "shelf.room_id points to `room` by its name, and no relation follows it: declare \
             it where both models are seen (`zeste::relations! { <model of shelf>.room_id -> \
             <model of room> as …, back …; }`), and list it in `app()`, `.relations(…)`; or \
             say that no relation follows it, #[fk(table = \"room\", unfollowed)]"
    );
    // The same when the room is not in the application's schema at all.
    let problems = lint(&[Table::of::<Shelf>()], &[]);
    assert!(matches!(
        problems[..],
        [Problem::UnknownTable {
            target: "room",
            by_table: true,
            ..
        }]
    ));
}

/// Typed keys, by their table: a crate that cannot see `TypedRoom`
/// names its key `zeste::table_key!("typed_room")`.
#[derive(Debug, Clone, Model)]
#[model(table = "typed_room")]
struct TypedRoom {
    id: TypedRoomId,
}

#[derive(zeste::Relation)]
#[relation(from = Bulb, key = room_id, to = TypedRoom, name = room, back = bulbs)]
struct BulbRoomRelation;

#[derive(Debug, Clone, Model)]
#[model(table = "bulb")]
struct Bulb {
    id: BulbId,
    #[fk(table = "typed_room", on_delete = cascade)]
    room_id: zeste::table_key!("typed_room"),
    /// Points to a room, holds a bulb's key: a mistake.
    #[fk(table = "typed_room", on_delete = cascade, unfollowed)]
    other_room_id: zeste::table_key!("bulb"),
    /// No key, a misspelt table.
    spare_id: Option<zeste::table_key!("typed_rooom")>,
}

#[test]
fn a_typed_key_holds_the_keys_of_the_table_it_points_to() {
    let room: TypedRoomId = TypedRoomId::new(1);
    let bulb = Bulb {
        id: BulbId::new(2),
        room_id: room,
        other_room_id: BulbId::new(3),
        spare_id: None,
    };
    // A key by the table's name is the model's key: the same type.
    assert_eq!(bulb.room_id, room);
    assert_eq!(
        messages(&[Table::of::<TypedRoom>(), Table::of::<Bulb>()]),
        [
            "bulb.other_room_id points to typed_room but its type holds the keys of bulb: \
                 name typed_room's key (`zeste::table_key!(\"typed_room\")` or its model's alias)",
            "bulb.spare_id's type holds the keys of a table no model has (a misspelt name?)",
        ]
    );
}

/// Three mistakes in names: the table of a key, the column of a
/// reverse relation, and a table said to have no model that has one.
#[derive(Debug, Clone, Model)]
#[model(table = "book")]
struct Book {
    id: i64,
    #[fk(table = "shelff", on_delete = cascade)]
    shelf_id: i64,
    #[fk(table = "room", external)]
    room_id: Option<i64>,
    pages: i64,
}

#[derive(Debug, Clone, Model)]
#[model(table = "author")]
#[reverse(name = books, model = Book, fk = "author_id")]
#[reverse(name = long_books, model = Book, fk = "pages")]
#[reverse(name = shelved, model = Book, fk = "shelf_id")]
struct Author {
    id: i64,
}

#[test]
fn names_that_name_nothing_are_reported() {
    let tables = [
        Table::of::<Room>(),
        Table::of::<Shelf>(),
        Table::of::<Book>(),
        Table::of::<Author>(),
    ];
    assert_eq!(
        messages(&tables),
        [
            "book.shelf_id points to `shelff`, which no model of the application has: \
                 check the name in #[fk(table = \"shelff\")], or say that the table has no \
                 model with #[fk(table = \"shelff\", external)]",
            "book.room_id is declared `external`, but `room` has a model in the \
                 application: remove `external`, and declare the relation on that model",
            "the relation `books` of `author` is declared on book.author_id: that table \
                 has no such column",
            "the relation `long_books` of `author` is declared on book.pages: that column \
                 is not declared as a key (#[fk(..)])",
            "the relation `shelved` of `author` is declared on book.shelf_id: that column \
                 is a key to another table",
        ]
    );
}
