//! `Serializer`, `Resource` and `actions`: what they declare. What they do
//! with a database is covered by the sample's HTTP tests.

use std::collections::HashMap;

use zeste::api::permissions::resolve;
use zeste::api::{ApiError, Ctx, FieldSet, Identity, Method};
use zeste::prelude::*;
use zeste::{Resource, Serializer, actions};

use super::{AUTHOR_BOOKS, Author, BOOK_TAGS, Book, Tag};

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Tag)]
pub struct TagOut {
    #[field(mandatory)]
    pub code: Option<i64>,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Author)]
pub struct AuthorOut {
    #[field(mandatory)]
    pub id: Option<i64>,
    pub name: Option<String>,
    // A nullable column: selected and NULL goes out as null.
    pub born: Option<Option<i32>>,
}

async fn sales(_: &Ctx, keys: Vec<i64>) -> Result<HashMap<i64, i64>, ApiError> {
    Ok(keys.into_iter().map(|k| (k, k * 10)).collect())
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Book)]
pub struct BookOut {
    #[field(mandatory)]
    pub id: Option<i64>,
    pub title: Option<String>,
    // A keyword field: the JSON name is `type`.
    pub r#type: Option<String>,
    #[field(name = "author", mandatory)]
    pub author_id: Option<i64>,
    // The model field differs from the serializer's.
    #[field(name = "editor", column = edited_by)]
    pub editor_id: Option<Option<i64>>,
    #[nested(key = author_id, fields(id, name), on_request)]
    pub author_details: Option<AuthorOut>,
    // A nullable key that must go out as null when it is NULL.
    #[nested(key = edited_by, on_request)]
    pub editor_details: Option<Option<AuthorOut>>,
    #[nested(many, m2m = BOOK_TAGS, on_request, implies(title))]
    pub tags_details: Option<Vec<TagOut>>,
    #[computed(loader = sales, key = id, on_request)]
    pub sales: Option<i64>,
}

/// A computed field without `reads(..)`: what it reads cannot be told,
/// and an answer that selects it is not kept by a cache.
#[test]
fn unknown_tables() {
    let select = |fields: &str| {
        zeste::api::fields::FieldSet::from_params(
            BookOut::FIELDS,
            BookOut::ALIASES,
            &zeste::api::QueryParams::parse(&format!("fields={fields}")),
            zeste::api::fields::UnknownFields::Ignore,
            None,
        )
        .unwrap()
    };
    assert!(BookOut::tables_for(&select("id,title")).is_some());
    assert_eq!(BookOut::tables_for(&select("id,sales")), None);
}

#[test]
fn field_table() {
    let fields: Vec<(&str, bool, bool, &[&str])> = BookOut::FIELDS
        .iter()
        .map(|f| (f.name, f.mandatory, f.on_request, f.implies))
        .collect();
    assert_eq!(
        fields,
        vec![
            ("id", true, false, &[][..]),
            ("title", false, false, &[][..]),
            ("type", false, false, &[][..]),
            ("author", true, false, &[][..]),
            ("editor", false, false, &[][..]),
            ("author_details", false, true, &[][..]),
            ("editor_details", false, true, &[][..]),
            ("tags_details", false, true, &["title"][..]),
            ("sales", false, true, &[][..]),
        ]
    );
}

#[test]
fn build_and_serialize_without_relations() {
    let book = Book {
        id: 7,
        title: "Vingt mille lieues".into(),
        r#type: "novel".into(),
        pages: 400,
        rating: None,
        keywords: vec![],
        author_id: 3,
        edited_by: None,
    };
    // No on-request field selected: nothing to load.
    let fields = FieldSet::defaults(BookOut::FIELDS);
    let out = BookOut::build(book.clone(), &mut Default::default(), &fields);
    assert_eq!(
        serde_json::to_value(&out).unwrap(),
        serde_json::json!({
            "id": 7, "title": "Vingt mille lieues", "type": "novel", "author": 3,
            // Selected and NULL: null. Unselected fields are absent.
            "editor": null,
        })
    );
    let only = FieldSet::only(BookOut::FIELDS, &["type"]);
    let out = BookOut::build(book, &mut Default::default(), &only);
    assert_eq!(serde_json::to_string(&out).unwrap(), r#"{"type":"novel"}"#);
}

/// An output read back from an answer (`Deserialize`, what a test's
/// typed call does): by the JSON names, an absent field `None`, a null
/// `Some(None)`, a key the output does not have refused.
#[test]
fn an_answer_reads_back() {
    let book = Book {
        id: 7,
        title: "Vingt mille lieues".into(),
        r#type: "novel".into(),
        pages: 400,
        rating: None,
        keywords: vec![],
        author_id: 3,
        edited_by: None,
    };
    let out = BookOut::build(
        book,
        &mut Default::default(),
        &FieldSet::defaults(BookOut::FIELDS),
    );
    let read: BookOut = serde_json::from_value(serde_json::to_value(&out).unwrap()).unwrap();
    assert_eq!(read.id, Some(7));
    assert_eq!(read.r#type.as_deref(), Some("novel"));
    assert_eq!(read.editor_id, Some(None));
    assert!(read.sales.is_none(), "not sent, not selected");
    let error = serde_json::from_value::<BookOut>(serde_json::json!({"id": 1, "pages": 3}))
        .unwrap_err()
        .to_string();
    assert!(error.contains("`BookOut` has no field `pages`"), "{error}");
    let error = serde_json::from_value::<BookOut>(serde_json::json!({"id": "x"}))
        .unwrap_err()
        .to_string();
    assert!(error.starts_with("`BookOut.id`: invalid type"), "{error}");
}

/// `skip_null` on a field, `skip_nulls` on the serializer: a null value
/// is left out, as an unselected field is (DRF's dotted source through
/// a null key, a `NoNullModelSerializer` of one's own).
#[test]
fn a_null_can_be_left_out() {
    #[derive(Debug, Clone, Serializer)]
    #[serializer(model = Author)]
    pub struct OneField {
        pub id: Option<i64>,
        #[field(skip_null)]
        pub born: Option<Option<i32>>,
    }
    #[derive(Debug, Clone, Serializer)]
    #[serializer(model = Author, skip_nulls)]
    pub struct Every {
        pub id: Option<i64>,
        pub born: Option<Option<i32>>,
    }
    assert_eq!(
        serde_json::to_value(OneField {
            id: Some(1),
            born: Some(None)
        })
        .unwrap(),
        serde_json::json!({ "id": 1 })
    );
    assert_eq!(
        serde_json::to_value(OneField {
            id: Some(1),
            born: Some(Some(1828))
        })
        .unwrap(),
        serde_json::json!({ "id": 1, "born": 1828 })
    );
    assert_eq!(
        serde_json::to_value(Every {
            id: Some(1),
            born: Some(None)
        })
        .unwrap(),
        serde_json::json!({ "id": 1 })
    );
    // The document (never null, "Left out when null."): the sample's
    // OpenAPI snapshot, `manager_name`.
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    Full,
    Member,
    Public,
}

#[derive(Resource)]
#[resource(
        model = Book,
        path = "books",
        out = BookOut,
        mode = Mode,
        actions,
        page_size = 20,
        max_page_size = 200,
        ignore_unknown_fields
    )]
#[rule(superuser, mode = Mode::Full)]
#[rule(group("library_*", STAFF_ROOM), actions(list, retrieve, lend), mode = Mode::Member)]
#[rule(anyone, actions(list, top), mode = Mode::Public)]
#[mode(Mode::Full, query = Query::new())]
#[mode(Mode::Member, query = Query::new().filter(Book::author_id().ne(user.id)), hide(sales))]
#[mode(Mode::Public, query = Query::new().filter(Book::pages().lt(100)), hide(sales, editor, author_details.name))]
#[search(Book::title(), unaccent)]
#[search(Book::author().name())]
#[ordering(by(id, title, author = Book::author().name()), default("title", "-id"))]
pub struct BookResource;

#[actions]
impl BookResource {
    /// A detail action: it has an object.
    #[action(POST)]
    pub async fn lend(_ctx: &Ctx, book: Book, mode: Mode) -> Result<String, ApiError> {
        Ok(format!("{} lent in {mode:?} mode", book.title))
    }

    /// A list-level action, under another name than its function.
    #[action(GET, name = "top")]
    pub async fn best(#[query(default = 1)] n: i64) -> Result<Vec<i64>, ApiError> {
        Ok(vec![n])
    }

    /// Not an action: no attribute.
    pub fn helper() -> i64 {
        1
    }
}

/// A resource with one mode and no filter.
#[derive(Resource)]
#[resource(model = Author, path = "authors", out = AuthorOut,
               query = Query::new().filter(Author::books().any(|_| Cond::Const(true))))]
#[rule(authenticated)]
pub struct AuthorResource;

fn user(superuser: bool, groups: &[&str]) -> Identity {
    Identity {
        id: 9.into(),
        is_superuser: superuser,
        is_staff: false,
        groups: groups.iter().map(|g| (*g).to_owned()).collect(),
        group_ids: Default::default(),
        ..Default::default()
    }
}

/// A group's slug, written once.
const STAFF_ROOM: &str = "staff_room";

#[test]
fn the_groups_a_resource_names() {
    // A slug may be a constant; the resource says those it names.
    let api = zeste::api::Api::new("library").resource::<BookResource>();
    let named = api.resources()[0].served.groups();
    assert_eq!(named, ["library_*", "staff_room"]);
    // Compared with the groups there are: a pattern needs one match.
    let known = ["library_42".to_owned(), "staf_room".to_owned()];
    assert_eq!(zeste::api::unknown_groups(&named, &known), ["staff_room"]);
}

#[test]
fn rules_and_modes() {
    let rules = BookResource::rules();
    let member = user(false, &["library_42"]);
    assert_eq!(
        resolve(&rules, Some(&user(true, &[])), "lend"),
        Some(Mode::Full)
    );
    assert_eq!(resolve(&rules, Some(&member), "lend"), Some(Mode::Member));
    assert_eq!(resolve(&rules, Some(&member), "top"), Some(Mode::Public));
    assert_eq!(resolve(&rules, None, "list"), Some(Mode::Public));
    assert_eq!(resolve(&rules, None, "retrieve"), None);

    assert_eq!(BookResource::hidden_fields(Mode::Full), &[] as &[&str]);
    assert_eq!(BookResource::hidden_fields(Mode::Member), ["sales"]);
    assert_eq!(
        BookResource::hidden_fields(Mode::Public),
        ["sales", "editor", "author_details.name"]
    );

    assert_eq!(
        resolve(&AuthorResource::rules(), Some(&member), "anything"),
        Some(())
    );
    assert_eq!(resolve(&AuthorResource::rules(), None, "list"), None);
}

#[test]
fn declared_settings() {
    assert_eq!(BookResource::PATH, "books");
    assert_eq!(
        (BookResource::PAGE.size, BookResource::PAGE.max_size),
        (20, 200)
    );
    assert_eq!(
        BookResource::UNKNOWN_FIELDS,
        zeste::api::UnknownFields::Ignore
    );
    assert_eq!(BookResource::search().len(), 2);
    let ordering = BookResource::ordering();
    let names: Vec<&str> = ordering.fields.iter().map(|f| f.name).collect();
    assert_eq!(names, ["id", "title", "author"]);
    assert_eq!(ordering.default, ["title", "-id"]);

    let actions: Vec<(&str, bool, Method)> = BookResource::actions()
        .iter()
        .map(|a| (a.name, a.detail, a.method))
        .collect();
    assert_eq!(
        actions,
        [("lend", true, Method::Post), ("top", false, Method::Get)]
    );
    assert_eq!(BookResource::helper(), 1);
    assert!(AuthorResource::actions().is_empty());
    let _ = &AUTHOR_BOOKS;
}

/// The document each user is served: the operations its rules let
/// them call (a group by its pattern), and its output without what
/// their mode hides, nested fields included.
#[test]
fn each_user_is_served_their_document() {
    use zeste::api::openapi::Document;
    let documents = Document::new("Books", "1")
        .group("library", "The library")
        .resource::<BookResource>()
        .documents();
    let member = zeste::api::Identity {
        groups: vec!["library_12".to_owned()],
        group_ids: Default::default(),
        ..Default::default()
    };
    let other = zeste::api::Identity {
        groups: vec!["kitchen".to_owned()],
        group_ids: Default::default(),
        ..Default::default()
    };
    let operations = |document: &serde_json::Value| -> Vec<String> {
        let mut out: Vec<String> = document["paths"]
            .as_object()
            .unwrap()
            .iter()
            .flat_map(|(path, item)| {
                item.as_object()
                    .unwrap()
                    .keys()
                    .map(move |m| format!("{m} {path}"))
            })
            .collect();
        out.sort();
        out
    };
    let anyone = documents.for_user(None);
    assert_eq!(operations(&anyone), ["get /books", "get /books/top"]);
    assert_eq!(
        operations(&documents.for_user(Some(&member))),
        [
            "get /books",
            "get /books/top",
            "get /books/{id}",
            "post /books/{id}/lend"
        ]
    );
    // A signed-in user no rule names: the open operations, no more.
    assert_eq!(
        operations(&documents.for_user(Some(&other))),
        ["get /books", "get /books/top"]
    );
    // The public mode hides sales, editor, and the author's name: the
    // list's page is a copy, its books a copy, their author a copy.
    let schemas = &anyone["components"]["schemas"];
    let page = anyone["paths"]["/books"]["get"]["responses"]["200"]["content"]["application/json"]
        ["schema"]["$ref"]
        .as_str()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap();
    assert_eq!(
        page,
        "Page_of_BookOut_without_sales_editor_author_details_name"
    );
    let book = &schemas["BookOut_without_sales_editor_author_details_name"]["properties"];
    assert!(book["sales"].is_null() && book["editor"].is_null());
    assert!(book["title"].is_object());
    let author = book["author_details"].to_string();
    assert!(author.contains("AuthorOut_without_name"), "{author}");
    let author = &schemas["AuthorOut_without_name"]["properties"];
    assert!(author["name"].is_null() && author["id"].is_object());
    // The originals are used by nothing anyone may call: left out.
    assert!(schemas["BookOut"].is_null());
    // A member's mode hides sales only.
    let theirs = documents.for_user(Some(&member));
    assert!(theirs["components"]["schemas"]["BookOut_without_sales"].is_object());
    // The whole document is as it was.
    assert!(documents.full()["components"]["schemas"]["BookOut"].is_object());
    assert_eq!(documents.domains(), [("library", "The library")]);
}
