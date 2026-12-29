//! `#[derive(TextChoices)]`: the values of a column as an enum. What the
//! one declaration gives (values, labels, JSON, schema), then, on
//! PostgreSQL, a column that holds values from before its choices: kept by
//! an enum that says so, an error that names them for one that does not.

use serde_json::json;
use zeste::api::ParamType as _;
use zeste::prelude::*;
use zeste::{Input, TextChoices};

/// Only its choices.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TextChoices)]
pub enum Strict {
    #[default]
    #[choice("open", "Open")]
    Open,
    /// No label: the variant's name, spaced.
    #[choice("closed")]
    ClosedForGood,
}

/// Its choices, an empty value that means something, and whatever the
/// column held before.
#[derive(Debug, Clone, Default, PartialEq, Eq, TextChoices)]
pub enum Kept {
    #[default]
    #[choice("open", "Open")]
    Open,
    #[choice("closed", "Closed for good")]
    Closed,
    #[choice("", "Not said")]
    NotSaid,
    #[choice(other)]
    Other(String),
}

#[derive(Debug, Clone, Model)]
#[model(table = "ticket")]
pub struct Ticket {
    pub id: i64,
    #[column(max_length = 20)]
    pub state: Kept,
}

/// The same table, read by a type that keeps nothing else.
#[derive(Debug, Clone, Model)]
#[model(table = "ticket")]
pub struct StrictTicket {
    pub id: i64,
    #[column(max_length = 20)]
    pub state: Strict,
}

#[derive(Debug, Input)]
#[input(model = Ticket)]
pub struct TicketIn {
    pub state: Option<Kept>,
}

#[test]
fn one_declaration_gives_values_labels_and_json() {
    assert_eq!(
        Strict::CHOICES,
        [("open", "Open"), ("closed", "Closed for good")]
    );
    assert_eq!(Strict::ClosedForGood.value(), "closed");
    assert_eq!(Strict::ClosedForGood.label(), "Closed for good");
    assert_eq!(Strict::ClosedForGood.to_string(), "closed");
    assert_eq!(Strict::choice("open"), Some(Strict::Open));
    assert_eq!(Strict::choice("old"), None);
    assert_eq!(Strict::from_value("old"), None);
    assert_eq!("closed".parse::<Strict>(), Ok(Strict::ClosedForGood));
    assert_eq!(
        "old".parse::<Strict>(),
        Err("\"old\" is not a valid choice.".to_owned())
    );

    // Out as its value, in as one of its choices.
    assert_eq!(serde_json::to_value(Strict::Open).unwrap(), json!("open"));
    assert_eq!(
        serde_json::from_value::<Strict>(json!("closed")).unwrap(),
        Strict::ClosedForGood
    );
    assert!(serde_json::from_value::<Strict>(json!("old")).is_err());

    // The OpenAPI document: an enumeration, its labels beside.
    let mut components = zeste::api::openapi::Components::default();
    assert_eq!(
        <Strict as zeste::api::openapi::JsonSchema>::schema(&mut components),
        json!({
            "type": "string",
            "enum": ["open", "closed"],
            "x-enum-descriptions": ["Open", "Closed for good"],
            "description": "`open`: Open; `closed`: Closed for good",
        })
    );
    assert_eq!(
        <Strict as zeste::api::ParamType>::schema()["enum"],
        json!(["open", "closed"])
    );
    let refused = Strict::parse("old").map_err(|m| m.to_string());
    assert_eq!(refused, Err("Select a valid choice.".to_owned()));
}

#[test]
fn a_type_that_keeps_the_other_values() {
    const { assert!(Kept::OPEN && !Strict::OPEN) };
    let old = Kept::Other("old-state".to_owned());
    assert_eq!(Kept::from_value("old-state"), Some(old.clone()));
    // Not a choice, though it is a value.
    assert_eq!(Kept::choice("old-state"), None);
    assert!(!old.is_choice() && Kept::Closed.is_choice());
    // Itself, as its value and as its label.
    assert_eq!((old.value(), old.label()), ("old-state", "old-state"));
    assert_eq!(Kept::NotSaid.label(), "Not said");
    assert_eq!(Kept::from_value(""), Some(Kept::NotSaid));
    // Sent as it is; a filter may ask for it.
    assert_eq!(serde_json::to_value(&old).unwrap(), json!("old-state"));
    assert_eq!("old-state".parse::<Kept>(), Ok(old));
    // A client cannot send it.
    assert!(serde_json::from_value::<Kept>(json!("old-state")).is_err());
    let refused = TicketIn::parse(&json!({ "state": "old-state" }), false).unwrap_err();
    assert_eq!(
        refused.body(),
        json!({ "state": ["\"old-state\" is not a valid choice."] })
    );
    assert!(TicketIn::parse(&json!({ "state": "closed" }), false).is_ok());

    // The document does not promise an enumeration: an answer may hold
    // another value.
    let mut components = zeste::api::openapi::Components::default();
    let schema = <Kept as zeste::api::openapi::JsonSchema>::schema(&mut components);
    assert_eq!(schema.get("enum"), None);
    assert_eq!(schema["x-choices"], json!(["open", "closed", ""]));
}

#[tokio::test]
async fn a_column_with_values_from_before_its_choices() {
    let Some(url) = zeste::db::testing::database_url() else {
        return;
    };
    let db = Db::connect_fresh_schema(&url, "zeste_choices")
        .await
        .expect("a schema");
    // The column is a text of the length said.
    let ddl = zeste::schema::ddl(&[zeste::schema::Table::of::<Ticket>()]);
    assert!(
        ddl.contains("\"state\" character varying(20) NOT NULL"),
        "{ddl}"
    );
    db.batch_execute(&ddl).await.unwrap();
    db.batch_execute(
        "INSERT INTO ticket (id, state) VALUES (1, 'open'), (2, 'old-state'), (3, '')",
    )
    .await
    .unwrap();

    // Read: a choice, the value from before as it is, the empty one.
    let by_id = Query::<Ticket>::new().order_by([Ticket::id().asc()]);
    let mut tickets = db.all(&by_id).await.unwrap();
    let states: Vec<Kept> = tickets.iter().map(|t| t.state.clone()).collect();
    assert_eq!(
        states,
        [
            Kept::Open,
            Kept::Other("old-state".to_owned()),
            Kept::NotSaid
        ]
    );

    // Written back as it was: saving the object loses nothing.
    tickets[1].save(&db).await.unwrap();
    let raw: Vec<(String,)> = db
        .query_sql("SELECT state FROM ticket WHERE id = 2", &[])
        .await
        .unwrap();
    assert_eq!(raw[0].0, "old-state");

    // Compared: with a choice, and with the value from before.
    let closed = Query::<Ticket>::new().filter(Ticket::state().eq(Kept::Closed));
    assert_eq!(db.count(&closed).await.unwrap(), 0);
    let old = Query::<Ticket>::new().filter(Ticket::state().eq(Kept::Other("old-state".into())));
    assert_eq!(db.count(&old).await.unwrap(), 1);
    let known = Query::<Ticket>::new().filter(Ticket::state().in_([Kept::Open, Kept::NotSaid]));
    assert_eq!(db.count(&known).await.unwrap(), 2);

    // A type that keeps nothing else: the row is an error that names the
    // value and says how to keep it; the rows of its choices are read.
    let strict = Query::<StrictTicket>::new().order_by([StrictTicket::id().asc()]);
    let refused = db.all(&strict).await.unwrap_err().to_string();
    assert!(
        refused.contains("`old-state` is not a choice of"),
        "{refused}"
    );
    assert!(refused.contains("#[choice(other)]"), "{refused}");
    let open = strict.filter(StrictTicket::state().eq(Strict::Open));
    let read = db.all(&open).await.unwrap();
    assert_eq!((read.len(), read[0].state), (1, Strict::Open));

    // What `dbcheck` says of the table: the values that are not choices,
    // with their rows, and whether the type keeps them.
    let kept = db
        .check_choices(&[zeste::schema::Table::of::<Ticket>()])
        .await
        .unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].values, [("old-state".to_owned(), 1)]);
    assert_eq!(
        kept[0].to_string(),
        "ticket.state: 1 rows hold a value that is not a choice, kept by its type: \
         `old-state` (1)"
    );
    let unreadable = db
        .check_choices(&[zeste::schema::Table::of::<StrictTicket>()])
        .await
        .unwrap();
    assert!(!unreadable[0].kept);
    assert_eq!(
        unreadable[0].values,
        [("".to_owned(), 1), ("old-state".to_owned(), 1)]
    );
    assert!(unreadable[0].to_string().contains("and cannot be read"));
    // A model without a column of choices is not read.
    assert_eq!(
        zeste::schema::Table::of::<Ticket>().columns[0].choices,
        None
    );

    // Set by an update, as any value.
    let closing = Update::<Ticket>::new()
        .set(Ticket::state(), Kept::Closed)
        .filter(Ticket::id().eq(2));
    assert_eq!(db.execute(&closing).await.unwrap(), 1);
    assert_eq!(db.count(&closed).await.unwrap(), 1);
}

/// A list of choices: Django's `ArrayField` of a `CharField` with
/// `choices`.
#[derive(Debug, Clone, Model)]
#[model(table = "tagged")]
pub struct Tagged {
    pub id: i64,
    #[column(max_length = 20)]
    pub tags: Vec<Kept>,
}

/// The same table, read by a type that keeps nothing else.
#[derive(Debug, Clone, Model)]
#[model(table = "tagged")]
pub struct StrictTagged {
    pub id: i64,
    #[column(max_length = 20)]
    pub tags: Vec<Strict>,
}

#[derive(Debug, Input)]
#[input(model = StrictTagged)]
pub struct StrictTaggedIn {
    pub tags: Option<Vec<Strict>>,
}

#[test]
fn a_list_of_choices_is_told_and_checked_by_its_element() {
    // The column's choices are its element's.
    let table = zeste::schema::Table::of::<StrictTagged>();
    let column = table.columns.iter().find(|c| c.name == "tags").unwrap();
    assert_eq!(column.sql_type, "character varying(20)[]");
    assert_eq!(
        column.choices.map(|c| (c.values, c.open)),
        Some((Strict::CHOICES, false))
    );
    // In the document: an array of the enumeration.
    let mut components = zeste::api::openapi::Components::default();
    let schema = <Vec<Strict> as zeste::api::openapi::JsonSchema>::schema(&mut components);
    assert_eq!(schema["type"], json!("array"));
    assert_eq!(schema["items"]["enum"], json!(["open", "closed"]));
    // A client sends only choices, each one checked.
    let refused = StrictTaggedIn::parse(&json!({ "tags": ["open", "old"] }), false).unwrap_err();
    assert!(
        refused.body().to_string().contains("is not a valid choice"),
        "{}",
        refused.body()
    );
    assert!(StrictTaggedIn::parse(&json!({ "tags": ["open", "closed"] }), false).is_ok());
}

#[tokio::test]
async fn a_list_of_choices_in_a_column() {
    let Some(url) = zeste::db::testing::database_url() else {
        return;
    };
    let db = Db::connect_fresh_schema(&url, "zeste_choices_list")
        .await
        .expect("a schema");
    let ddl = zeste::schema::ddl(&[zeste::schema::Table::of::<Tagged>()]);
    assert!(
        ddl.contains("\"tags\" character varying(20)[] NOT NULL"),
        "{ddl}"
    );
    db.batch_execute(&ddl).await.unwrap();
    db.batch_execute(
        "INSERT INTO tagged (id, tags) VALUES (1, '{open}'), (2, '{open,closed}'), \
         (3, '{old,closed,old}'), (4, '{}'), (5, '{older}')",
    )
    .await
    .unwrap();

    // Read, each element its choice or, kept, as it is.
    let by_id = Query::<Tagged>::new().order_by([Tagged::id().asc()]);
    let mut rows = db.all(&by_id).await.unwrap();
    assert_eq!(rows[1].tags, [Kept::Open, Kept::Closed]);
    let old = Kept::Other("old".to_owned());
    assert_eq!(rows[2].tags, [old.clone(), Kept::Closed, old]);
    assert!(rows[3].tags.is_empty());

    // Written back as it was.
    rows[2].save(&db).await.unwrap();
    let raw: Vec<(Vec<String>,)> = db
        .query_sql("SELECT tags FROM tagged WHERE id = 3", &[])
        .await
        .unwrap();
    assert_eq!(raw[0].0, ["old", "closed", "old"]);

    // Filtered by its choices: at least one (`&&`), every one (`@>`).
    let any = Query::<Tagged>::new().filter(Tagged::tags().overlaps([Kept::Closed]));
    assert_eq!(db.count(&any).await.unwrap(), 2);
    let every = Query::<Tagged>::new().filter(Tagged::tags().contains([Kept::Open, Kept::Closed]));
    assert_eq!(db.count(&every).await.unwrap(), 1);

    // Set by an update, as a list.
    let set = Update::<Tagged>::new()
        .set(Tagged::tags(), vec![Kept::Open, Kept::Closed])
        .filter(Tagged::id().eq(4));
    assert_eq!(db.execute(&set).await.unwrap(), 1);
    let open = Query::<Tagged>::new().filter(Tagged::tags().overlaps([Kept::Open]));
    assert_eq!(db.count(&open).await.unwrap(), 3);

    // A type that keeps nothing else cannot read row 3 or 5.
    let strict = Query::<StrictTagged>::new().order_by([StrictTagged::id().asc()]);
    let refused = db.all(&strict).await.unwrap_err().to_string();
    assert!(refused.contains("is not a choice of"), "{refused}");
    let readable = strict.filter(StrictTagged::id().in_([1, 2]));
    assert_eq!(
        db.all(&readable).await.unwrap()[1].tags,
        [Strict::Open, Strict::ClosedForGood]
    );

    // `dbcheck`: each value with the rows that hold it, once per row.
    let found = db
        .check_choices(&[zeste::schema::Table::of::<StrictTagged>()])
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].values,
        [("old".to_owned(), 1), ("older".to_owned(), 1)]
    );
    assert_eq!(found[0].rows(), 2);
    assert_eq!(
        found[0].to_string(),
        "tagged.tags: 2 rows hold a value that is not a choice, and cannot be read: \
         `old` (1), `older` (1)"
    );
}
