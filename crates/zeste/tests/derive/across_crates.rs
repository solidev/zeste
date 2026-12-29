//! Relations between models of two crates. A crate cannot name a model of a
//! crate that depends on it: the relation along a key to it is then
//! declared where both are seen (`zeste::relations!`). Two modules stand
//! for the two crates here; `lower` never names `upper`.

use zeste::prelude::*;
use zeste::schema::Schema;

use super::sql;

mod lower {
    use zeste::prelude::*;

    /// Points to a room, a model of the crate above: by its table.
    #[derive(Debug, Clone, Model)]
    #[model(table = "shelf")]
    pub struct Shelf {
        pub id: i64,
        #[column(max_length = 50)]
        pub name: String,
        #[fk(table = "room", on_delete = set_null)]
        pub room_id: Option<i64>,
    }
}

mod upper {
    use zeste::prelude::*;

    use super::lower::Shelf;

    /// Knows the shelves: the relation along their key is declared
    /// here, both ways.
    #[derive(Debug, Clone, Model)]
    #[model(table = "room")]
    pub struct Room {
        pub id: i64,
        #[column(max_length = 50)]
        pub name: String,
    }

    zeste::relations! {
        Shelf.room_id -> Room as room, back shelves;
    }

    /// Points down to a shelf, and gives the shelf its books.
    #[derive(Debug, Clone, Model)]
    #[model(table = "book")]
    pub struct Volume {
        pub id: i64,
        #[fk(Shelf, on_delete = cascade, reverse = volumes)]
        pub shelf_id: i64,
    }
}

use lower::Shelf;
// What the upper crate adds to the lower crate's model.
use upper::{Room, RoomShelves, ShelfPathVolumes, ShelfRoom, ShelfVolumes, Volume};

#[test]
fn a_relation_is_declared_from_the_crate_that_knows_both() {
    // Upward: the shelf's room, declared beside the room.
    let q = Query::<Shelf>::new().filter(Shelf::room().name().eq("Hall"));
    insta::assert_snapshot!("upward_relation", sql(q));
    // The room's side of it, the relation back.
    let q = Query::<Room>::new().filter(Room::shelves().count().ge(2));
    assert!(sql(q).contains(r#""t1"."room_id" = "t0"."id""#));
    // Downward, back: the shelf's volumes, declared on the volume's key.
    let q = Query::<Shelf>::new().select((Shelf::id(), Shelf::volumes().count()));
    insta::assert_snapshot!("reverse_from_the_key", sql(q));
    // And further along a path: the volumes of the shelf of a volume.
    let q = Query::<Volume>::new().filter(
        Volume::shelf()
            .volumes()
            .any(|v| v.id().ne(Volume::id().outer())),
    );
    assert!(sql(q).contains("EXISTS"));
}

#[test]
fn a_key_to_a_table_is_still_a_constraint() {
    let room = Shelf::COLUMN_DEFS
        .iter()
        .find(|c| c.name == "room_id")
        .unwrap();
    let reference = room.references.expect("a foreign key");
    assert_eq!((reference.table, reference.column), ("room", "id"));
    assert!(matches!(
        reference.on_delete,
        zeste::schema::OnDelete::SetNull
    ));
    let ddl = zeste::schema::ddl(&[
        zeste::schema::Table::of::<Shelf>(),
        zeste::schema::Table::of::<Room>(),
    ]);
    assert!(
        ddl.contains(r#"REFERENCES "room" ("id") ON DELETE SET NULL"#),
        "{ddl}"
    );
}
