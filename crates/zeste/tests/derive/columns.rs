//! `#[zeste::serializer]`: fields generated from the model's columns, the
//! model in a sibling module (named by `use` and by path); what the
//! derive then makes of them, as it does of fields written by hand.

use zeste::Serializer as _;
use zeste::api::{FieldSet, QueryParams};
use zeste::prelude::*;

/// The models, in a module of their own, as a crate's `models.rs`.
pub mod models {
    use zeste::prelude::*;

    #[derive(Debug, Clone, Model)]
    #[model(table = "col_region", prefix = "reg")]
    pub struct Region {
        pub id: RegionId,
        /// The region's name.
        #[column(max_length = 100)]
        pub name: String,
    }

    #[derive(Debug, Clone, Model)]
    #[model(table = "col_station")]
    pub struct Station {
        pub id: StationId,
        #[column(max_length = 8, unique)]
        pub code: String,
        pub name: String,
        // A keyword: sent as `type`.
        #[column(max_length = 10)]
        pub r#type: String,
        pub opened: Option<jiff::civil::Date>,
        #[fk(Region)]
        pub region_id: RegionId,
        pub platforms: Option<i32>,
    }
}

use models::{Region, RegionId, Station, StationId};

/// The region, by a path to its model.
#[zeste::serializer(model = models::Region, fields(id, name), mandatory(id))]
pub struct RegionOut;

/// Every column, a field of another kind among them.
#[zeste::serializer(model = Station, fields = all, mandatory(id, code))]
pub struct StationOut {
    #[nested(key = region_id, on_request)]
    pub region_details: Option<RegionOut>,
    /// Asked for.
    #[field(on_request)]
    pub platforms: _,
}

/// All but some; nulls left out.
#[zeste::serializer(model = Station, fields = all, exclude(region, opened), skip_nulls)]
pub struct StationShortOut;

/// Keys under their columns' names.
#[zeste::serializer(model = Station, fields(id, region_id), keys = columns)]
pub struct StationKeysOut;

fn station() -> Station {
    Station {
        id: StationId::new(7),
        code: "PNO".into(),
        name: "Paris Nord".into(),
        r#type: "main".into(),
        opened: None,
        region_id: RegionId::new(3),
        platforms: None,
    }
}

/// The fields, in DRF's order: the key, the fields written, the other
/// columns in the model's order, the keys last.
#[test]
fn the_fields_and_their_order() {
    let names: Vec<(&str, bool, bool)> = StationOut::FIELDS
        .iter()
        .map(|f| (f.name, f.mandatory, f.on_request))
        .collect();
    assert_eq!(
        names,
        vec![
            ("id", true, false),
            ("region_details", false, true),
            ("platforms", false, true),
            ("code", true, false),
            ("name", false, false),
            ("type", false, false),
            ("opened", false, false),
            ("region", false, false),
        ]
    );
    let short: Vec<&str> = StationShortOut::FIELDS.iter().map(|f| f.name).collect();
    assert_eq!(short, ["id", "code", "name", "type", "platforms"]);
    let keys: Vec<&str> = StationKeysOut::FIELDS.iter().map(|f| f.name).collect();
    assert_eq!(keys, ["id", "region_id"]);
}

/// Built from a row, as a serializer written by hand: a key under its
/// relation's name, with its model's prefix; a nullable column null.
#[test]
fn what_goes_out() {
    let out = StationOut::build(
        station(),
        &mut Default::default(),
        &FieldSet::defaults(StationOut::FIELDS),
    );
    assert_eq!(
        serde_json::to_value(&out).unwrap(),
        serde_json::json!({
            "id": 7, "code": "PNO", "name": "Paris Nord", "type": "main",
            "opened": null, "region": "reg_3",
        })
    );
    let _: Option<StationId> = out.id;
    let _: Option<Option<jiff::civil::Date>> = out.opened;
    let short = StationShortOut::build(
        station(),
        &mut Default::default(),
        &FieldSet::defaults(StationShortOut::FIELDS),
    );
    assert_eq!(
        serde_json::to_value(&short).unwrap(),
        serde_json::json!({ "id": 7, "code": "PNO", "name": "Paris Nord", "type": "main" })
    );
}

/// `?fields=` and `?omit=` name generated fields as written ones.
#[test]
fn a_request_selects_them() {
    let select = |query: &str| {
        FieldSet::from_params(
            StationOut::FIELDS,
            StationOut::ALIASES,
            &QueryParams::parse(query),
            zeste::api::fields::UnknownFields::Reject,
            None,
        )
        .unwrap()
    };
    let out = StationOut::build(
        station(),
        &mut Default::default(),
        &select("fields=type,region"),
    );
    // `id` and `code` are mandatory.
    assert_eq!(
        serde_json::to_value(&out).unwrap(),
        serde_json::json!({ "id": 7, "code": "PNO", "type": "main", "region": "reg_3" })
    );
    let out = StationOut::build(
        station(),
        &mut Default::default(),
        &select("omit=name,opened"),
    );
    assert_eq!(
        serde_json::to_value(&out).unwrap(),
        serde_json::json!({ "id": 7, "code": "PNO", "type": "main", "region": "reg_3" })
    );
}

/// The document: a generated field described by its column's doc
/// comment.
#[test]
fn the_document_reads_the_models_docs() {
    let region = Region {
        id: RegionId::new(3),
        name: "Nord".into(),
    };
    let out = RegionOut::build(
        region,
        &mut Default::default(),
        &FieldSet::defaults(RegionOut::FIELDS),
    );
    assert_eq!(
        serde_json::to_value(&out).unwrap(),
        serde_json::json!({ "id": "reg_3", "name": "Nord" })
    );
    let mut components = zeste::api::openapi::Components::default();
    let reference = <RegionOut as zeste::api::openapi::JsonSchema>::schema(&mut components);
    let schema = components.resolve(&reference).unwrap();
    assert_eq!(
        schema["properties"]["name"]["description"],
        "The region's name."
    );
    // A column without a doc comment has none of its own.
    assert_eq!(schema["properties"]["id"]["description"], "Always sent.");
}

/// A mode hides a generated field by its name as sent: checked as a
/// written one's.
#[allow(dead_code)]
#[derive(zeste::Resource)]
#[resource(model = Station, path = "stations", out = StationOut, mode = Mode)]
#[rule(staff, mode = Mode::All)]
#[rule(anyone, mode = Mode::Public)]
#[mode(Mode::All, query = Query::new())]
#[mode(Mode::Public, query = Query::new(), hide(region, opened))]
pub struct StationResource;

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    All,
    Public,
}

/// `times = local`: every `DateTime` column as Django's local time, a
/// nullable one through `local_opt`; a field that says its own `with`
/// keeps it.
#[cfg(feature = "django")]
mod times {
    use jiff::Timestamp;
    use zeste::Serializer as _;
    use zeste::api::FieldSet;
    use zeste::django::time::LocalDateTime;
    use zeste::prelude::*;

    #[derive(Debug, Clone, Model)]
    #[model(table = "col_note")]
    pub struct Note {
        pub id: i64,
        pub created: Timestamp,
        pub seen: Option<Timestamp>,
        pub sent: Timestamp,
    }

    /// As stored, with its zone.
    fn stored(moment: Timestamp) -> String {
        moment.to_string()
    }

    #[zeste::serializer(model = Note, fields = all, times = local)]
    pub struct NoteOut {
        #[field(with = stored)]
        pub sent: Option<String>,
    }

    #[test]
    fn local_times() {
        let moment = "2024-03-10T18:37:54Z".parse::<Timestamp>().unwrap();
        let note = Note {
            id: 1,
            created: moment,
            seen: None,
            sent: moment,
        };
        let out = NoteOut::build(
            note,
            &mut Default::default(),
            &FieldSet::defaults(NoteOut::FIELDS),
        );
        let _: Option<LocalDateTime> = out.created;
        let _: Option<Option<LocalDateTime>> = out.seen;
        // UTC until the application sets its zone.
        assert_eq!(
            serde_json::to_value(&out).unwrap(),
            serde_json::json!({
                "id": 1, "sent": "2024-03-10T18:37:54Z",
                "created": "2024-03-10T18:37:54", "seen": null,
            })
        );
    }
}
