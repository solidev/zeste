//! Translated fields (`#[i18n]`): the application's languages, from
//! `[workspace.metadata.zeste] languages` in zeste's own Cargo.toml (`fr`,
//! `en`, `es`).

#![cfg(feature = "i18n")]

use zeste::i18n::{Langs, Language};

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

#[test]
fn the_languages_are_the_workspaces() {
    assert_eq!(Lang::CODES, ["fr", "en", "es"]);
    assert_eq!(Lang::master(), Lang::Fr);
    assert_eq!(Lang::Es.index(), 2);
    assert_eq!("en".parse::<Lang>(), Ok(Lang::En));
    assert!(
        "de".parse::<Lang>()
            .unwrap_err()
            .contains("not a language of the application (fr, en, es)")
    );
    assert_eq!(Lang::Es.to_string(), "es");
    assert_eq!(serde_json::to_string(&Lang::En).unwrap(), "\"en\"");
    assert_eq!(serde_json::from_str::<Lang>("\"es\"").unwrap(), Lang::Es);
    assert!(serde_json::from_str::<Lang>("\"de\"").is_err());
    let langs: Langs<Lang> = Lang::Es.into();
    assert_eq!(langs.iter().collect::<Vec<_>>(), [Lang::Es, Lang::Fr]);
}

mod models {
    use zeste::prelude::*;

    /// An article, its title and slug translated.
    #[zeste::i18n]
    #[derive(Debug, Clone, Model)]
    #[model(table = "i18n_article")]
    pub struct Article {
        pub id: ArticleId,
        /// Its title.
        #[i18n]
        #[column(max_length = 200)]
        pub title: String,
        #[i18n]
        #[column(unique, max_length = 50)]
        pub slug: String,
        #[i18n]
        pub body: Option<String>,
        pub views: i32,
    }
}

use models::{Article, ArticleId};
use zeste::prelude::*;

fn article() -> Article {
    Article {
        id: ArticleId::new(1),
        title_fr: "Le talc".to_owned(),
        title_en: Some("Talc".to_owned()),
        title_es: None,
        slug_fr: "talc".to_owned(),
        slug_en: None,
        slug_es: None,
        body_fr: None,
        body_en: Some("Body".to_owned()),
        body_es: None,
        views: 0,
    }
}

#[test]
fn a_translated_field_is_a_column_per_language() {
    let table = zeste::schema::Table::of::<Article>();
    let columns: Vec<(&str, bool)> = table.columns.iter().map(|c| (c.name, c.nullable)).collect();
    assert_eq!(
        columns,
        [
            ("id", false),
            ("title_fr", false),
            ("title_en", true),
            ("title_es", true),
            ("slug_fr", false),
            ("slug_en", true),
            ("slug_es", true),
            ("body_fr", true),
            ("body_en", true),
            ("body_es", true),
            ("views", false),
        ]
    );
}

#[test]
fn the_accessors_fall_back_along_the_languages() {
    let a = article();
    assert_eq!(a.title(Lang::En), "Talc");
    assert_eq!(a.title(Lang::Es), "Le talc");
    assert_eq!(a.title([Lang::Es, Lang::En]), "Talc");
    assert_eq!(a.title_only(Lang::Es), None);
    assert_eq!(a.title_only(Lang::Fr), Some("Le talc"));
    assert_eq!(a.body(Lang::Fr), None);
    assert_eq!(a.body(Lang::Es), None);
    assert_eq!(a.body([Lang::Es, Lang::En]), Some("Body"));
}

#[test]
fn the_expression_is_a_coalesce_along_the_languages() {
    let query = Query::<Article>::new()
        .filter(
            Article::i18n()
                .title([Lang::Es, Lang::En])
                .icontains("talc"),
        )
        .order_by([Article::i18n().title(Lang::En).asc()]);
    let sql = query
        .as_select()
        .render(&zeste::query::dialect::Postgres)
        .unwrap();
    assert!(
        sql.text
            .contains(r#"COALESCE("t0"."title_es", "t0"."title_en", "t0"."title_fr")"#),
        "{}",
        sql.text
    );
    assert!(
        sql.text
            .contains(r#"ORDER BY COALESCE("t0"."title_en", "t0"."title_fr")"#),
        "{}",
        sql.text
    );
    // The master alone: its column.
    let master = Query::<Article>::new().filter(Article::i18n().title(Lang::Fr).eq("x"));
    let sql = master
        .as_select()
        .render(&zeste::query::dialect::Postgres)
        .unwrap();
    assert!(!sql.text.contains("COALESCE"), "{}", sql.text);
}

/// On PostgreSQL: the columns made, the master's required, each language's
/// slug unique on its own (`NULL`s do not collide), a filter and an
/// ordering along the languages.
#[tokio::test]
async fn translated_columns_on_postgresql() {
    let Some(url) = zeste::db::testing::database_url() else {
        return;
    };
    let db = Db::connect_fresh_schema(&url, "zeste_i18n_columns")
        .await
        .unwrap();
    db.batch_execute(&zeste::schema::ddl(
        &[zeste::schema::Table::of::<Article>()],
    ))
    .await
    .unwrap();
    let first = article();
    first.insert(&db).await.unwrap();
    let mut second = article();
    second.id = ArticleId::new(2);
    second.title_fr = "Le mica".to_owned();
    second.title_en = None;
    second.title_es = Some("La mica".to_owned());
    second.slug_fr = "mica".to_owned();
    second.insert(&db).await.unwrap();
    // Each language's slug is unique.
    let mut twin = article();
    twin.id = ArticleId::new(3);
    twin.slug_fr = "other".to_owned();
    twin.slug_en = Some("talc".to_owned());
    twin.insert(&db).await.unwrap();
    let mut clash = article();
    clash.id = ArticleId::new(4);
    clash.slug_fr = "another".to_owned();
    clash.slug_en = Some("talc".to_owned());
    assert!(clash.insert(&db).await.is_err());
    // Along the languages: Spanish, then English, then French.
    let langs = [Lang::Es, Lang::En];
    let titles: Vec<(String,)> = db
        .rows(
            &Query::<Article>::new()
                .order_by([Article::i18n().title(langs).asc(), Article::id().asc()])
                .select((Article::i18n().title(langs),)),
        )
        .await
        .unwrap();
    assert_eq!(
        titles,
        [
            ("La mica".to_owned(),),
            ("Talc".to_owned(),),
            ("Talc".to_owned(),)
        ]
    );
    let found = db
        .count(&Query::<Article>::new().filter(Article::i18n().title(Lang::En).eq("Le mica")))
        .await
        .unwrap();
    assert_eq!(found, 1);
}

mod reviewed {
    use zeste::prelude::*;

    /// A product, its name's translations with their statuses.
    #[zeste::i18n(status)]
    #[derive(Debug, Clone, Model)]
    #[model(table = "i18n_product")]
    #[index(i18n_order(name))]
    pub struct Product {
        pub id: ProductId,
        #[i18n]
        pub name: String,
        #[i18n]
        pub keywords: Option<String>,
    }
}

use reviewed::{Product, ProductI18n, ProductId};
use zeste::i18n::{Accept, Entry, Status};

fn product() -> Product {
    Product {
        id: ProductId::new(1),
        name_fr: "Talc".to_owned(),
        name_en: Some("Talcum".to_owned()),
        name_es: Some("Talco".to_owned()),
        keywords_fr: Some("poudre".to_owned()),
        keywords_en: Some("powder".to_owned()),
        keywords_es: None,
        i18n_en: Json(ProductI18n {
            name: Some(Entry::now(Status::Reviewed)),
            keywords: Some(Entry::now(Status::Stale)),
        }),
        i18n_es: Json(ProductI18n {
            name: Some(Entry::now(Status::Auto)),
            keywords: None,
        }),
    }
}

#[test]
fn a_translation_is_read_when_its_status_is_accepted() {
    let p = product();
    // The default: every status but `stale`.
    assert_eq!(p.name(Lang::En), "Talcum");
    assert_eq!(p.keywords(Lang::En), Some("poudre"));
    assert_eq!(p.name(Lang::Es), "Talco");
    // Reviewed only: the automatic Spanish is skipped.
    let reviewed = Accept::only(&[Status::Reviewed]);
    assert_eq!(p.name_with([Lang::Es, Lang::En], reviewed), "Talcum");
    assert_eq!(p.name_with(Lang::Es, reviewed), "Talc");
    // Any: what exists.
    assert_eq!(p.keywords_with(Lang::En, Accept::any()), Some("powder"));
    // `_only` reads the text, whatever its status.
    assert_eq!(p.keywords_only(Lang::En), Some("powder"));
    let sql = Query::<Product>::new()
        .filter(Product::i18n().name_with(Lang::Es, reviewed).eq("x"))
        .as_select()
        .render(&zeste::query::dialect::Postgres)
        .unwrap();
    assert!(
        sql.text.contains(
            r#"COALESCE(CASE WHEN COALESCE(("t0"."i18n_es" -> 'name' ->> 'status'), 'none') IN ('reviewed') THEN "t0"."name_es" END, "t0"."name_fr")"#
        ),
        "{}",
        sql.text
    );
}

/// On PostgreSQL: a change of the master's text makes its field's
/// translations stale, not the others'; the same text, or a write of the
/// statuses with it, does not; `""` is written `NULL` but in the master.
#[tokio::test]
async fn statuses_on_postgresql() {
    let Some(url) = zeste::db::testing::database_url() else {
        return;
    };
    let db = Db::connect_fresh_schema(&url, "zeste_i18n_statuses")
        .await
        .unwrap();
    db.batch_execute(&zeste::schema::ddl(
        &[zeste::schema::Table::of::<Product>()],
    ))
    .await
    .unwrap();
    let mut p = product().insert(&db).await.unwrap();
    // The same text saved: nothing stale.
    p.save(&db).await.unwrap();
    p.refresh(&db).await.unwrap();
    assert_eq!(p.i18n_es.0.name.unwrap().status, Status::Auto);
    // The master's name changed: the name's translations are stale.
    p.name_fr = "Talc fin".to_owned();
    p.save(&db).await.unwrap();
    p.refresh(&db).await.unwrap();
    assert_eq!(p.i18n_en.0.name.unwrap().status, Status::Stale);
    assert_eq!(p.i18n_es.0.name.unwrap().status, Status::Stale);
    // The keywords' entries are left as they were (none in Spanish).
    assert_eq!(p.i18n_en.0.keywords.unwrap().status, Status::Stale);
    assert_eq!(p.i18n_es.0.keywords, None);
    // A stale translation is no longer read.
    assert_eq!(p.name([Lang::Es, Lang::En]), "Talc fin");
    let found: Vec<(String,)> = db
        .rows(&Query::<Product>::new().select((Product::i18n().name(Lang::En),)))
        .await
        .unwrap();
    assert_eq!(found, [("Talc fin".to_owned(),)]);
    // A translation job writes the text and its status together: kept.
    p.name_fr = "Talc très fin".to_owned();
    p.name_en = Some("Fine talcum".to_owned());
    p.i18n_en.0.name = Some(Entry::now(Status::Auto));
    p.save(&db).await.unwrap();
    p.refresh(&db).await.unwrap();
    assert_eq!(p.i18n_en.0.name.unwrap().status, Status::Auto);
    assert_eq!(p.name(Lang::En), "Fine talcum");
    // `""`: NULL in a translation, kept in the master.
    p.keywords_en = Some(String::new());
    p.keywords_fr = Some(String::new());
    p.save(&db).await.unwrap();
    p.refresh(&db).await.unwrap();
    assert_eq!(p.keywords_en, None);
    assert_eq!(p.keywords_fr.as_deref(), Some(""));
}

mod searched {
    use zeste::db::types::TsVector;
    use zeste::prelude::*;

    /// A note, searched in every language, each in its configuration.
    #[zeste::i18n]
    #[allow(dead_code)]
    #[derive(Debug, Clone, Model)]
    #[model(table = "i18n_note")]
    #[index(gin(search))]
    pub struct Note {
        pub id: NoteId,
        #[i18n]
        pub text: String,
        /// Its words: made by the database.
        #[i18n]
        #[column(
            sql = "tsvector",
            generated = "to_tsvector('{config}', coalesce({text}, ''))"
        )]
        pub search: TsVector,
    }
}

#[tokio::test]
async fn a_vector_per_language_in_its_configuration() {
    use searched::{Note, NoteId};
    let table = zeste::schema::Table::of::<Note>();
    let generated: Vec<(&str, Option<String>)> = table
        .columns
        .iter()
        .filter(|c| c.name.starts_with("search"))
        .map(|c| (c.name, c.generated.map(str::to_owned)))
        .collect();
    assert_eq!(
        generated,
        [
            (
                "search_fr",
                Some("to_tsvector('french', coalesce(text_fr, ''))".to_owned())
            ),
            (
                "search_en",
                Some("to_tsvector('english', coalesce(text_en, ''))".to_owned())
            ),
            (
                "search_es",
                Some("to_tsvector('simple', coalesce(text_es, ''))".to_owned())
            ),
        ]
    );
    let Some(url) = zeste::db::testing::database_url() else {
        return;
    };
    let db = Db::connect_fresh_schema(&url, "zeste_i18n_search")
        .await
        .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[table]))
        .await
        .unwrap();
    db.batch_execute(
        "INSERT INTO i18n_note (id, text_fr, text_en) VALUES
         (1, 'Les gares de nuit', 'The night stations'),
         (2, 'Un train', NULL)",
    )
    .await
    .unwrap();
    let ids = |cond: Cond| {
        let db = db.clone();
        async move {
            db.all(
                &Query::<Note>::new()
                    .filter(cond)
                    .order_by([Note::id().asc()]),
            )
            .await
            .unwrap()
            .into_iter()
            .map(|n| n.id)
            .collect::<Vec<NoteId>>()
        }
    };
    // French stems in French, English stems in English.
    assert_eq!(ids(Note::i18n().search("gare")).await, [NoteId::new(1)]);
    assert_eq!(ids(Note::i18n().search("station")).await, [NoteId::new(1)]);
    assert_eq!(
        ids(Note::i18n().search_in(Lang::En, "gare")).await,
        Vec::<NoteId>::new()
    );
    assert_eq!(ids(Note::i18n().search("trains")).await, [NoteId::new(2)]);
}

/// The API: an output with every language's column, one with each
/// translated field once (`i18n = one`) in the request's languages, a
/// search over every language, an ordering by one language's column.
#[cfg(feature = "testing")]
mod api {
    use serde_json::json;
    use zeste::api::{Api, ApiError, Ctx, QueryParams, resource};
    use zeste::testing::Client;
    use zeste::{Application, Resource, actions};

    use super::Lang;
    use super::reviewed::Product;

    #[zeste::serializer(model = Product, fields = all, exclude(i18n_en, i18n_es))]
    pub struct ProductOut;

    #[zeste::serializer(model = Product, fields = all, exclude(i18n_en, i18n_es), i18n = one)]
    pub struct ProductPage;

    /// Every column: the back-office's.
    #[derive(Resource)]
    #[resource(model = Product, path = "products", out = ProductOut)]
    #[rule(anyone)]
    #[search(i18n(Product::name()))]
    #[ordering(by(id, name_fr, name_en, i18n(name)), default("id"))]
    pub struct Products;

    /// Each translated field once: the public pages'.
    #[derive(Resource)]
    #[resource(model = Product, path = "pages", out = ProductPage, actions)]
    #[rule(anyone)]
    pub struct Pages;

    #[actions]
    impl Pages {
        /// The product in English (what a request's language will say).
        #[action(GET)]
        pub async fn english(ctx: &Ctx, product: Product) -> Result<ProductPage, ApiError> {
            let ctx = ctx.with_langs(Lang::En);
            resource::serialize_one::<Pages>(&ctx, (), product, &QueryParams::default()).await
        }
    }

    fn app() -> Application {
        Application::new("Products", "1")
            .api(Api::new("shop").resource::<Products>().resource::<Pages>())
            .languages::<Lang>()
    }

    #[tokio::test]
    async fn outputs_of_translated_fields() {
        let app = app();
        let Some(db) = zeste::testing::fresh_schema(&app, "zeste_i18n_api").await else {
            return;
        };
        db.batch_execute(&zeste::schema::ddl(
            &[zeste::schema::Table::of::<Product>()],
        ))
        .await
        .unwrap();
        super::product().insert(&db).await.unwrap();
        let mut second = super::product();
        second.id = super::ProductId::new(2);
        second.name_fr = "Mica".to_owned();
        second.name_en = None;
        second.name_es = Some("Mica brillante".to_owned());
        second.insert(&db).await.unwrap();
        let client = Client::new(&app, &db);
        // Every column.
        let one = client.get("/products/1").await.assert_status(200).json();
        assert_eq!(
            (one["name_fr"].clone(), one["name_en"].clone()),
            (json!("Talc"), json!("Talcum"))
        );
        // Searched in every language (`i18n(Product::name())`, a search
        // per column): the Spanish "brillante".
        let found = client.get("/products?search=brillante").await.json();
        assert_eq!(found["results"].as_array().unwrap().len(), 1, "{found}");
        // Ordered by the English name (nulls last).
        let ordered = client.get("/products?ordering=name_en").await.json();
        assert_eq!(ordered["results"][0]["id"], 1, "{ordered}");
        // By the translated name in one word: the request's language, else
        // the master (`COALESCE(name_en, name_fr)`).
        let mut third = super::product();
        third.id = super::ProductId::new(3);
        third.name_fr = "Zinc".to_owned();
        third.name_en = Some("Aluminium".to_owned());
        third.name_es = None;
        third.insert(&db).await.unwrap();
        let ids = |answer: serde_json::Value| -> Vec<i64> {
            let rows = answer["results"].as_array().unwrap().iter();
            rows.map(|r| r["id"].as_i64().unwrap()).collect()
        };
        let french = client.get("/products?ordering=name").await.json();
        assert_eq!(ids(french), [2, 1, 3]);
        let english = client.get("/products?ordering=name&lang=en").await.json();
        assert_eq!(ids(english), [3, 2, 1]);
        let back = client.get("/products?ordering=-name&lang=en").await.json();
        assert_eq!(ids(back), [1, 2, 3]);
        third.delete(&db).await.unwrap();
        // Its indexes: one per language but the master, on what the
        // ordering reads.
        let ddl = zeste::schema::ddl(&[zeste::schema::Table::of::<Product>()]);
        for index in [
            r#"CREATE INDEX "i18n_product_name_en_order_idx" ON "i18n_product" (COALESCE(name_en, name_fr))"#,
            r#"CREATE INDEX "i18n_product_name_es_order_idx" ON "i18n_product" (COALESCE(name_es, name_fr))"#,
        ] {
            assert!(ddl.contains(index), "{index}\n{ddl}");
        }
        assert!(!ddl.contains("name_fr_order_idx"), "{ddl}");
        // PostgreSQL reads the index for the ordering zeste writes.
        let order = super::reviewed::Product::i18n().__zeste_i18n_name_order(&[1, 0]);
        let query = zeste::query::Query::<Product>::new().order_by([order.asc()]);
        let sql = query.to_sql().unwrap();
        let tx = db.begin().await.unwrap();
        tx.db()
            .batch_execute("SET LOCAL enable_seqscan = off")
            .await
            .unwrap();
        let plan: Vec<(String,)> = tx
            .db()
            .query_sql(&format!("EXPLAIN {}", sql.text), &sql.params)
            .await
            .unwrap();
        let plan: Vec<String> = plan.into_iter().map(|(line,)| line).collect();
        assert!(
            plan.iter()
                .any(|l| l.contains("i18n_product_name_en_order_idx")),
            "{plan:?}"
        );
        tx.rollback().await.unwrap();
        // Once: the master's until the request says another language.
        let page = client.get("/pages/1").await.assert_status(200).json();
        assert_eq!(page["name"], "Talc", "{page}");
        assert!(page.get("name_fr").is_none(), "{page}");
        assert_eq!(page["keywords"], "poudre");
        let english = client
            .get("/pages/1/english")
            .await
            .assert_status(200)
            .json();
        assert_eq!(english["name"], "Talcum", "{english}");
        // The stale English keywords are not shown: the French.
        assert_eq!(english["keywords"], "poudre", "{english}");
        // The request's language: `Accept-Language`, then `?lang=` over it.
        let asked = client
            .get("/pages/1")
            .header("accept-language", "en-GB,en;q=0.8")
            .await;
        asked.assert_status(200);
        assert_eq!(asked.header("content-language"), Some("en"));
        assert_eq!(asked.json()["name"], "Talcum");
        let spanish = client
            .get("/pages/2?lang=es")
            .header("accept-language", "en")
            .await;
        spanish.assert_status(200);
        assert_eq!(spanish.header("content-language"), Some("es"));
        assert_eq!(spanish.json()["name"], "Mica brillante");
        // English asked, none written: along the list, the master.
        let none = client
            .get("/pages/2")
            .header("accept-language", "en")
            .await
            .json();
        assert_eq!(none["name"], "Mica", "{none}");
        // A language the application does not have: the master.
        let unknown = client.get("/pages/1?lang=de").await;
        assert_eq!(unknown.header("content-language"), Some("fr"));
        assert_eq!(unknown.json()["name"], "Talc");
        // The user's language (their profile, here their key): over
        // `Accept-Language`, under `?lang=`.
        let profiled = Client::new(
            &app.clone()
                .user_language(|user| (user.id.to_string() == "7").then(|| "es".to_owned())),
            &db,
        )
        .as_identity(zeste::api::Identity {
            id: 7.into(),
            ..Default::default()
        });
        let theirs = profiled
            .get("/pages/2")
            .header("accept-language", "en")
            .await;
        assert_eq!(theirs.json()["name"], "Mica brillante");
        let asked = profiled.get("/pages/1?lang=en").await;
        assert_eq!(asked.json()["name"], "Talcum");
        // The document: one field `name`, a text.
        let document = app.openapi();
        let schema = &document["components"]["schemas"]["ProductPage"]["properties"];
        assert_eq!(schema["name"]["type"], "string", "{schema}");
        assert!(schema.get("name_en").is_none(), "{schema}");
        // `lang` on every read, one of the languages.
        let list = &document["paths"]["/pages"]["get"]["parameters"];
        let lang = list
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "lang")
            .unwrap_or_else(|| panic!("{list}"));
        assert_eq!(lang["schema"]["enum"], json!(["fr", "en", "es"]));
    }
}
