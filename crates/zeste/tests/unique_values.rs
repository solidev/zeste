//! The uniqueness an input checks (`unique(..)`, here from the model's
//! `#[unique]`), on columns of every type: a date, a uuid, an enumerated
//! type, an amount; in JSON, in a form whose values are texts, and with a
//! value the input normalizes. The refusal is a 400, never the database's
//! error. On PostgreSQL.
#![cfg(feature = "testing")]

use serde_json::{Value, json};
use zeste::api::Api;
use zeste::db::jiff::{Timestamp, civil::Date};
use zeste::db::types::Uuid;
use zeste::prelude::*;
use zeste::testing::{Client, Multipart};
use zeste::{Application, Resource};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, zeste::EnumType)]
#[enum_type(name = "uv_side")]
pub enum Side {
    #[default]
    Left,
    Right,
}

/// A price of an offer, from a day.
#[derive(Debug, Clone, Model)]
#[model(table = "uv_price")]
#[unique(on(offer_id, starts_on))]
pub struct Price {
    pub id: PriceId,
    pub offer_id: i64,
    pub starts_on: Date,
    pub cents: i64,
}

/// A seat: a uuid, an enumerated type, a moment and a boolean.
#[derive(Debug, Clone, Model)]
#[model(table = "uv_seat")]
#[unique(on(train, side, opens, window))]
pub struct Seat {
    pub id: SeatId,
    pub train: Uuid,
    pub side: Side,
    pub opens: Timestamp,
    pub window: bool,
    #[column(unique, max_length = 20)]
    pub code: Option<String>,
}

#[zeste::serializer(model = Price, fields = all)]
pub struct PriceOut;
#[zeste::input(model = Price, fields = all)]
pub struct PriceIn;
#[zeste::serializer(model = Seat, fields = all)]
pub struct SeatOut;
#[zeste::input(model = Seat, fields = all)]
pub struct SeatIn {
    #[input(normalize = str::to_uppercase)]
    pub code: Option<Option<String>>,
}

#[derive(Resource)]
#[resource(model = Price, path = "prices", out = PriceOut, input = PriceIn)]
#[rule(anyone)]
pub struct Prices;

#[derive(Resource)]
#[resource(model = Seat, path = "seats", out = SeatOut, input = SeatIn)]
#[rule(anyone)]
pub struct Seats;

async fn client(schema: &str) -> Option<Client> {
    let api = Api::new("v1").resource::<Prices>().resource::<Seats>();
    let app = Application::new("Unique", "1").api(api);
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    let tables = [
        zeste::schema::Table::of::<Price>(),
        zeste::schema::Table::of::<Seat>(),
    ];
    db.batch_execute(&zeste::schema::ddl(&tables))
        .await
        .unwrap();
    Some(Client::new(&app, &db))
}

/// The two fields of a price, said together.
fn same_price() -> Value {
    json!({ "non_field_errors": ["The fields offer_id, starts_on must make a unique set."] })
}

#[tokio::test]
async fn a_date_in_a_unique_set() {
    let Some(client) = client("unique_dates").await else {
        return;
    };
    let price = |day: &str| json!({ "offer_id": 7, "starts_on": day, "cents": 100 });
    let create = async |day: &str| client.post("/prices").json(&price(day)).await;
    assert_eq!(create("2027-01-01").await.status(), 201);
    let again = create("2027-01-01").await;
    assert_eq!((again.status(), again.json()), (400, same_price()));
    assert_eq!(create("2027-02-01").await.status(), 201);

    // A change: to what it is, to what another one is, the other field kept.
    let day = |day: &str| json!({ "starts_on": day });
    let change = async |body: Value| client.patch("/prices/2").json(&body).await;
    assert_eq!(change(day("2027-02-01")).await.status(), 200);
    assert_eq!(change(day("2027-01-01")).await.json(), same_price());
    assert_eq!(change(json!({ "cents": 5 })).await.status(), 200);
}

/// A form's values are all texts: `7` is the number 7 here too.
#[tokio::test]
async fn a_form_s_texts_in_a_unique_set() {
    let Some(client) = client("unique_forms").await else {
        return;
    };
    let create = async |day: &str| {
        let form = Multipart::new()
            .text("offer_id", "7")
            .text("starts_on", day)
            .text("cents", "100");
        client.post("/prices").multipart(form).await
    };
    assert_eq!(create("2027-01-01").await.status(), 201);
    let again = create("2027-01-01").await;
    assert_eq!((again.status(), again.json()), (400, same_price()));
    assert_eq!(create("2027-01-02").await.status(), 201);
}

#[tokio::test]
async fn a_uuid_an_enum_and_a_moment_in_a_unique_set() {
    let Some(client) = client("unique_types").await else {
        return;
    };
    let seat = |opens: &str, side: &str, code: Value| {
        json!({
            "train": "6F1C5B0E-0D6B-4B3E-9F57-6C1A2A3B4C5D",
            "side": side, "opens": opens, "window": true, "code": code,
        })
    };
    let create = async |body: Value| client.post("/seats").json(&body).await;
    let noon = "2027-01-01T12:00:00Z";
    assert_eq!(create(seat(noon, "left", json!("a1"))).await.status(), 201);
    // The same moment, written in another zone.
    let again = create(seat("2027-01-01T13:00:00+01:00", "left", Value::Null)).await;
    assert_eq!(again.status(), 400, "{}", again.json());
    assert_eq!(create(seat(noon, "right", Value::Null)).await.status(), 201);

    // The code is compared as it is written, normalized.
    let code = create(seat("2027-01-02T12:00:00Z", "left", json!(" a1 "))).await;
    let taken = json!({ "code": ["An object with this value already exists."] });
    assert_eq!((code.status(), code.json()), (400, taken));
}
