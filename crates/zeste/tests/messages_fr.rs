//! zeste's messages in the request's language: an application of three
//! languages answers a 400, a 401, a 404 and a 429 in French when the
//! request says `Accept-Language: fr` (or says nothing: French is the
//! application's master), in English when it asks for English or for a
//! language zeste does not translate; an application without languages in
//! English. On PostgreSQL.
#![cfg(all(feature = "testing", feature = "i18n"))]

use serde_json::{Value, json};
use zeste::api::{Api, ApiError, Ctx};
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, Resource, actions};

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

#[derive(Debug, Clone, Model)]
#[model(table = "msgfr_station")]
pub struct Station {
    pub id: i64,
    #[column(max_length = 10)]
    pub name: String,
}

#[zeste::serializer(model = Station, fields = all)]
pub struct StationOut;

#[zeste::input(model = Station, fields(name))]
pub struct StationIn;

/// Stations anyone reads and creates; a count throttled at once.
#[derive(Resource)]
#[resource(model = Station, path = "stations", out = StationOut, input = StationIn, actions)]
#[rule(anyone, actions(list, retrieve, create, count))]
#[rule(authenticated, actions(mine))]
pub struct Stations;

#[actions]
impl Stations {
    /// How many: once an hour.
    #[action(GET, throttle(anonymous = "1/hour"))]
    pub async fn count(ctx: &Ctx) -> Result<i64, ApiError> {
        Ok(ctx.db.count(&Query::<Station>::new()).await?)
    }

    /// For the signed in only.
    #[action(GET)]
    pub async fn mine(_ctx: &Ctx) -> Result<i64, ApiError> {
        Ok(0)
    }
}

fn app(languages: bool) -> Application {
    let app = Application::new("Stations", "1").api(Api::new("net").resource::<Stations>());
    match languages {
        true => app.languages::<Lang>(),
        false => app,
    }
}

/// A schema of its own, the stations' table made.
async fn database(app: &Application, schema: &str) -> Option<zeste::db::Db> {
    let db = zeste::testing::fresh_schema(app, schema).await?;
    let ddl = zeste::schema::ddl(&[zeste::schema::Table::of::<Station>()]);
    db.batch_execute(&ddl).await.unwrap();
    Some(db)
}

/// The `detail` of an answer, or its body.
fn said(body: &Value) -> Value {
    body.get("detail").cloned().unwrap_or_else(|| body.clone())
}

#[tokio::test]
async fn zeste_answers_in_the_request_s_language() {
    let app = app(true);
    let Some(db) = database(&app, "messages_fr").await else {
        return;
    };
    let fr = Client::new(&app, &db).header("accept-language", "fr");
    let blank = fr
        .post("/stations")
        .json(&json!({ "name": " " }))
        .unchecked()
        .await;
    assert_eq!(blank.status(), 400);
    assert_eq!(
        blank.json(),
        json!({ "name": ["Ce champ ne peut être vide."] })
    );
    let long = fr
        .post("/stations")
        .json(&json!({ "name": "Une très longue gare" }))
        .unchecked()
        .await;
    let long = long.json();
    assert_eq!(
        long["name"][0],
        "Assurez-vous que ce champ comporte au plus 10 caractères."
    );
    let missing = fr.get("/stations/999").unchecked().await;
    assert_eq!(said(&missing.json()), "Pas trouvé.");
    let mine = fr.get("/stations/mine").unchecked().await;
    assert_eq!(mine.status(), 401);
    assert_eq!(
        said(&mine.json()),
        "Informations d'authentification non fournies ou incorrectes."
    );
    fr.get("/stations/count").await;
    let throttled = fr.get("/stations/count").unchecked().await;
    assert_eq!(throttled.status(), 429);
    let detail = said(&throttled.json());
    assert!(
        detail
            .as_str()
            .unwrap()
            .starts_with("Requête ralentie. Disponible à nouveau dans ")
    );

    // The application's master is French: without a header, French; in
    // English when the request asks.
    let master = Client::new(&app, &db)
        .get("/stations/999")
        .unchecked()
        .await;
    assert_eq!(said(&master.json()), "Pas trouvé.");
    // `?fields=` and a body that is not JSON: zeste's sentences, whole.
    let fields = fr.get("/stations?fields=name(").unchecked().await;
    assert_eq!(said(&fields.json()), "`fields` : il manque un `)`.");
    let eof = fr
        .post("/stations")
        .body("application/json", "{")
        .unchecked()
        .await;
    let detail = said(&eof.json());
    assert_eq!(
        detail,
        "JSON invalide à la ligne 1, colonne 1 : il se termine trop tôt."
    );
    let syntax = fr
        .post("/stations")
        .body("application/json", "nom")
        .unchecked()
        .await;
    let detail = said(&syntax.json());
    assert_eq!(
        detail,
        "JSON invalide à la ligne 1, colonne 2 : ce texte n'est pas du JSON."
    );

    let en = Client::new(&app, &db).header("accept-language", "en");
    let blank = en
        .post("/stations")
        .json(&json!({ "name": " " }))
        .unchecked()
        .await;
    assert_eq!(
        blank.json(),
        json!({ "name": ["This field may not be blank."] })
    );
    let es = Client::new(&app, &db).header("accept-language", "es");
    let missing = es.get("/stations/999").unchecked().await;
    assert_eq!(
        said(&missing.json()),
        "Not found.",
        "zeste has no Spanish: its English"
    );
}

#[tokio::test]
async fn without_languages_in_english() {
    let app = app(false);
    let Some(db) = database(&app, "messages_en").await else {
        return;
    };
    let client = Client::new(&app, &db).header("accept-language", "fr");
    let missing = client.get("/stations/999").unchecked().await;
    assert_eq!(said(&missing.json()), "Not found.");
}
