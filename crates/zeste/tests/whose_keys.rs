//! Whose key a property of the OpenAPI document is (`x-resource`): a typed
//! key names its table's resource wherever it is sent or read, an object
//! its own; a table without a resource names none, one with two names its
//! `main`; a user's document names only what this user can open.

use serde_json::{Value, json};
use zeste::api::{Api, ApiError, Ctx, Identity};
use zeste::prelude::*;
use zeste::{Application, FilterSet, Resource, Serializer, actions};

#[derive(Debug, Clone, Model)]
#[model(table = "whose_person")]
pub struct Person {
    pub id: PersonId,
    pub name: String,
}

/// Served by nobody.
#[derive(Debug, Clone, Model)]
#[model(table = "whose_secret")]
pub struct Secret {
    pub id: SecretId,
    pub name: String,
}

/// Its keys go out as `tag_3`.
#[derive(Debug, Clone, Model)]
#[model(table = "whose_tag", prefix = "tag")]
pub struct Tag {
    pub id: TagId,
    pub name: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "whose_note")]
pub struct Note {
    pub id: NoteId,
    #[fk(Person)]
    pub author_id: PersonId,
    #[fk(Person)]
    pub reader_id: Option<PersonId>,
    #[fk(Secret)]
    pub secret_id: Option<SecretId>,
    #[fk(Tag)]
    pub tag_id: Option<TagId>,
    /// A raw key: its type does not say whose it is.
    #[fk(Person)]
    pub other_id: i64,
}

#[zeste::serializer(model = Person, fields = all)]
pub struct PersonOut;

/// A person inside a note.
#[derive(Debug, Clone, Serializer)]
#[serializer(model = Person)]
pub struct PersonBrief {
    pub name: Option<String>,
}

#[zeste::serializer(model = Note, fields = all)]
pub struct NoteOut {
    #[nested(key = author_id)]
    pub author_details: Option<PersonBrief>,
}

#[zeste::serializer(model = Tag, fields = all)]
pub struct TagOut;

#[zeste::input(model = Note, fields = all)]
pub struct NoteIn;

#[derive(Debug, Default, FilterSet)]
#[filterset(model = Note)]
pub struct NoteFilters {
    #[filter(path = Note::author_id())]
    pub author: Option<PersonId>,
    #[filter(path = Note::reader_id(), lookup = in)]
    pub readers: Option<Vec<PersonId>>,
}

#[derive(Resource)]
#[resource(model = Person, path = "crm/people", out = PersonOut)]
#[rule(staff)]
pub struct People;

#[derive(Resource)]
#[resource(model = Tag, path = "tags", out = TagOut)]
#[rule(anyone)]
pub struct Tags;

/// To whom a note is given.
#[derive(Debug, serde::Deserialize, zeste::JsonSchema)]
pub struct Give {
    pub to: PersonId,
}

#[derive(Resource)]
#[resource(model = Note, path = "notes", out = NoteOut, filters = NoteFilters, input = NoteIn, actions)]
#[rule(anyone)]
pub struct Notes;

#[actions]
impl Notes {
    /// Gives a note.
    #[action(POST)]
    pub async fn give(_ctx: &Ctx, _note: Note, #[body] give: Give) -> Result<PersonId, ApiError> {
        Ok(give.to)
    }
}

/// The people, as a directory shows them.
#[derive(Resource)]
#[resource(model = Person, path = "directory", out = PersonOut)]
#[rule(anyone)]
pub struct Directory;

/// The same, and it is the one.
#[derive(Resource)]
#[resource(model = Person, path = "directory", out = PersonOut, main)]
#[rule(anyone)]
pub struct MainDirectory;

fn app() -> Application {
    Application::new("Whose", "1").api(Api::new("crm").resource::<Notes>().resource::<People>())
}

fn app_with(api: Api) -> Application {
    app().api(api)
}

/// The `x-resource` of a property of a component.
fn of<'d>(document: &'d Value, schema: &str, property: &str) -> &'d Value {
    &document["components"]["schemas"][schema]["properties"][property]["x-resource"]
}

#[test]
fn a_typed_key_names_its_resource() {
    let document = app_with(Api::new("more").resource::<Tags>()).openapi();
    let people = json!("/crm/people");
    assert_eq!(of(&document, "NoteOut", "author"), &people);
    assert_eq!(of(&document, "NoteOut", "reader"), &people);
    assert_eq!(of(&document, "NoteIn", "author"), &people);
    assert_eq!(of(&document, "NoteIn", "reader"), &people);
    assert_eq!(of(&document, "Give", "to"), &people);
    // Sent with its prefix, it is a text, and a tag's all the same.
    assert_eq!(of(&document, "NoteOut", "tag"), &json!("/tags"));
    // No resource serves it; its type does not say it.
    assert_eq!(of(&document, "NoteOut", "secret"), &Value::Null);
    assert_eq!(of(&document, "NoteOut", "other"), &Value::Null);
    // The object itself.
    let schemas = &document["components"]["schemas"];
    assert_eq!(schemas["PersonBrief"]["x-resource"], people);
    assert_eq!(schemas["NoteOut"]["x-resource"], "/notes");
    // The answer of an action, and the filters: one key, several.
    let give = &document["paths"]["/notes/{id}/give"]["post"]["responses"]["200"];
    let answer = &give["content"]["application/json"]["schema"];
    assert_eq!(answer["x-resource"], people);
    let parameters = document["paths"]["/notes"]["get"]["parameters"].as_array();
    let filter = |name: &str| {
        let mut all = parameters.unwrap().iter();
        all.find(|p| p["name"] == name).unwrap()["schema"].to_string()
    };
    assert!(filter("author").contains(r#""x-resource":"/crm/people""#));
    assert!(
        filter("readers").contains(r#""x-resource":"/crm/people""#),
        "{}",
        filter("readers")
    );
    assert!(!document.to_string().contains("x-zeste-"));
}

#[test]
fn a_user_is_told_of_what_they_can_open() {
    let documents = app().documents();
    let staff = Identity {
        id: 1_i64.into(),
        is_superuser: false,
        is_staff: true,
        groups: Vec::new(),
        group_ids: Default::default(),
        data: None,
        scope: None,
    };
    let seen = documents.for_user(Some(&staff));
    assert_eq!(of(&seen, "NoteOut", "author"), "/crm/people");
    let anonymous = documents.for_user(None);
    assert_eq!(of(&anonymous, "NoteOut", "author"), &Value::Null);
    assert!(!anonymous.to_string().contains("x-zeste-"));
}

#[test]
fn two_resources_of_one_table() {
    let two = app_with(Api::new("more").resource::<Directory>());
    assert_eq!(of(&two.openapi(), "NoteOut", "author"), &Value::Null);
    assert_eq!(
        two.document_warnings(),
        [
            "`/crm/people`, `/directory` serve the table `whose_person`: the OpenAPI document \
             does not say which one its keys name (`x-resource`): write `main` in the \
             `#[resource(..)]` of one"
        ]
    );
    let main = app_with(Api::new("more").resource::<MainDirectory>());
    assert_eq!(of(&main.openapi(), "NoteOut", "author"), "/directory");
    assert!(main.document_warnings().is_empty());
    assert!(main.document_problems().is_empty());
}
