//! What a write changes besides its own resource (`touches(..)`): the
//! OpenAPI document names those resources, `zeste check` refuses a model
//! none serves, and the tests' client fails a request that wrote one it
//! does not name.
#![cfg(feature = "testing")]

use serde_json::{Value, json};
use zeste::api::{Api, ApiError, Ctx};
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, Resource, actions, endpoint};

#[derive(Debug, Clone, Model)]
#[model(table = "tch_order")]
pub struct Order {
    pub id: OrderId,
    pub total: i64,
}

#[derive(Debug, Clone, Model)]
#[model(table = "tch_bill")]
pub struct Bill {
    pub id: BillId,
    #[fk(Order)]
    pub order_id: OrderId,
}

/// Served by nobody.
#[derive(Debug, Clone, Model)]
#[model(table = "tch_trace")]
pub struct Trace {
    pub id: i64,
    pub text: String,
}

#[zeste::serializer(model = Order, fields = all)]
pub struct OrderOut;
#[zeste::input(model = Order, fields = all)]
pub struct OrderIn;
#[zeste::serializer(model = Bill, fields = all)]
pub struct BillOut;

#[derive(Resource)]
#[resource(
    model = Order,
    path = "orders",
    out = OrderOut,
    input = OrderIn,
    actions,
    touches(Bill)
)]
#[rule(anyone)]
pub struct Orders;

#[derive(Resource)]
#[resource(model = Bill, path = "bills", out = BillOut)]
#[rule(staff)]
pub struct Bills;

/// A bill of `order`, and a trace of it.
async fn bill(ctx: &Ctx, order: &Order) -> Result<(), ApiError> {
    let bill = Insert::<Bill>::new().value(Bill::order_id(), order.id);
    ctx.db.insert(&bill).await?;
    let written = Insert::<Trace>::new().value(Trace::text(), "billed");
    ctx.db.insert(&written).await?;
    Ok(())
}

#[actions]
impl Orders {
    // ANCHOR: touches
    /// Bills an order: its bill is another resource's.
    #[action(POST, touches(Bill))]
    pub async fn bill(ctx: &Ctx, order: Order) -> Result<OrderId, ApiError> {
        bill(ctx, &order).await?;
        Ok(order.id)
    }
    // ANCHOR_END: touches

    /// Says it touches nothing, and bills.
    #[action(POST, touches())]
    pub async fn hide(ctx: &Ctx, order: Order) -> Result<OrderId, ApiError> {
        bill(ctx, &order).await?;
        Ok(order.id)
    }

    /// Says nothing, and bills.
    #[action(POST)]
    pub async fn silent(ctx: &Ctx, order: Order) -> Result<OrderId, ApiError> {
        bill(ctx, &order).await?;
        Ok(order.id)
    }

    /// Writes its own table only.
    #[action(POST, touches())]
    pub async fn close(ctx: &Ctx, order: Order) -> Result<OrderId, ApiError> {
        let closed = Update::<Order>::new().set(Order::total(), 0_i64);
        ctx.db
            .execute(&closed.filter(Order::id().eq(order.id)))
            .await?;
        Ok(order.id)
    }
}

/// An endpoint has no table of its own.
#[endpoint(POST, path = "reset", rule(anyone), touches(Order, Bill))]
pub async fn reset(_ctx: &Ctx) -> Result<bool, ApiError> {
    Ok(true)
}

/// Names what no resource serves.
#[endpoint(POST, path = "trace", rule(anyone), touches(Trace))]
pub async fn trace(_ctx: &Ctx) -> Result<bool, ApiError> {
    Ok(true)
}

fn app() -> Application {
    Application::new("Touches", "1")
        .api(Api::new("sale").resource::<Orders>().resource::<Bills>())
        .endpoint(reset)
}

async fn client(schema: &str) -> Option<Client> {
    let app = app();
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Order>(),
        zeste::schema::Table::of::<Bill>(),
        zeste::schema::Table::of::<Trace>(),
    ]))
    .await
    .unwrap();
    db.batch_execute("INSERT INTO tch_order (total) VALUES (12)")
        .await
        .unwrap();
    Some(Client::new(&app, &db))
}

#[test]
fn the_document_names_the_resources() {
    let documents = app().documents();
    let touches = |document: &Value, path: &str, method: &str| {
        document["paths"][path][method]["x-touches"].clone()
    };
    let full = documents.full();
    assert_eq!(
        touches(full, "/orders/{id}/bill", "post"),
        json!(["/bills"])
    );
    assert_eq!(
        touches(full, "/reset", "post"),
        json!(["/bills", "/orders"])
    );
    // The resource's own writes, not its reads.
    assert_eq!(touches(full, "/orders", "post"), json!(["/bills"]));
    assert_eq!(touches(full, "/orders/{id}", "patch"), json!(["/bills"]));
    assert_eq!(touches(full, "/orders", "get"), Value::Null);
    for silent in ["hide", "silent", "close"] {
        let path = format!("/orders/{{id}}/{silent}");
        assert_eq!(touches(full, &path, "post"), Value::Null);
    }
    // The bills are the staff's.
    let anonymous = documents.for_user(None);
    assert_eq!(touches(&anonymous, "/reset", "post"), json!(["/orders"]));
    assert!(!anonymous.to_string().contains("x-zeste-"));
    assert!(app().document_problems().is_empty());
}

#[test]
fn a_model_no_resource_serves_is_refused() {
    assert_eq!(
        app().endpoint(trace).document_problems(),
        [
            "POST /trace: its `touches(..)` names the model of `tch_trace`, which no resource \
             serves: no screen shows it"
        ]
    );
}

#[tokio::test]
async fn what_it_says_is_what_it_writes() {
    let Some(client) = client("touches_said").await else {
        return;
    };
    for said in ["bill", "close", "silent"] {
        let answer = client.post(&format!("/orders/1/{said}")).await;
        assert_eq!(answer.status(), 200, "{said}");
    }
}

#[tokio::test]
#[should_panic(
    expected = "it wrote the table `tch_bill`, which `/bills` serves, and its `touches(..)` does not name its model"
)]
async fn a_table_it_does_not_say_fails_the_test() {
    let Some(client) = client("touches_untold").await else {
        panic!(
            "it wrote the table `tch_bill`, which `/bills` serves, and its `touches(..)` does not name its model (no database)"
        );
    };
    client.post("/orders/1/hide").await;
}
