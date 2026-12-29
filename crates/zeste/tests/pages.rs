//! HTML pages (`zeste::pages`): a site in zeste's three languages (`fr` at
//! the root, `en` and `es` under their codes), its pages rendered by
//! askama, segments read, URLs written in each language, `hreflang`
//! alternates, the language in `ctx.langs()`, a redirect, the 404 and 500
//! pages, `zeste check`'s problems; through the test client, axum and
//! actix-web. On PostgreSQL (the application's state wants a database).
#![cfg(all(
    feature = "testing",
    feature = "pages",
    feature = "axum",
    feature = "actix"
))]

use askama::Template;
use zeste::Application;
use zeste::i18n::Language;
use zeste::pages::{Html, Page, PageCall, PageError, Pages};
use zeste::testing::Client;

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

/// The UI's words: an exhaustive match per language.
#[derive(Clone, Copy)]
enum Word {
    Ingredient,
}

impl Word {
    fn in_(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Word::Ingredient, Lang::Fr) => "Ingrédient",
            (Word::Ingredient, Lang::En) => "Ingredient",
            (Word::Ingredient, Lang::Es) => "Ingrediente",
        }
    }
}

#[derive(Template)]
#[template(
    ext = "html",
    source = r#"<html lang="{{ lang }}"><head>{% for (code, url) in alternates %}<link rel="alternate" hreflang="{{ code }}" href="{{ url }}">{% endfor %}</head><body><h1>{{ word }}: {{ name }}</h1><a href="{{ home }}">home</a></body></html>"#
)]
struct IngredientPage {
    lang: &'static str,
    word: &'static str,
    name: String,
    home: String,
    alternates: Vec<(&'static str, String)>,
}

async fn home(page: PageCall<Lang>) -> Result<Html, PageError> {
    let langs: Vec<&str> = page.ctx.langs::<Lang>().iter().map(Lang::code).collect();
    Html::of(format!("home in {}", langs.join(",")))
}

async fn ingredient(page: PageCall<Lang>) -> Result<Html, PageError> {
    let slug: String = page.segment("slug")?;
    if slug == "missing" {
        return Err(PageError::NotFound);
    }
    Html::of(IngredientPage {
        lang: page.lang().code(),
        word: Word::Ingredient.in_(page.lang()),
        name: format!("<{slug}>"),
        home: page.url("home", &[]),
        alternates: page.alternates(),
    })
}

async fn numbered(page: PageCall<Lang>) -> Result<Html, PageError> {
    let n: u32 = page.segment("n")?;
    match n {
        0 => Err(PageError::Internal("zero".to_owned())),
        1 => Ok(Html::redirect(&page.url("numbered", &[("n", &2)]))),
        3 => Err(PageError::Status(403)),
        4 => Err(PageError::Status(410)),
        _ => Html::of(format!("number {n}")),
    }
}

async fn not_found(page: PageCall<Lang>) -> Result<Html, PageError> {
    Html::of(format!("404 ({})", page.lang().code()))
}

async fn failed(page: PageCall<Lang>, error: PageError) -> Result<Html, PageError> {
    Html::of(format!(
        "{} ({}): {error}",
        error.status(),
        page.lang().code()
    ))
}

async fn forbidden(page: PageCall<Lang>, _: PageError) -> Result<Html, PageError> {
    Html::of(format!("forbidden ({})", page.lang().code()))
}

fn site() -> Pages<Lang> {
    Pages::new()
        .page(Page::get("home").every_path("").to(home))
        .page(
            Page::get("ingredient")
                .path(Lang::Fr, "ingredient-cosmetique/{slug}")
                .path(Lang::En, "cosmetic-ingredient/{slug}")
                .path(Lang::Es, "ingrediente/{slug}")
                .to(ingredient),
        )
        .page(Page::get("numbered").every_path("n/{n}").to(numbered))
        .not_found(not_found)
        .status_page(403, forbidden)
        .error(failed)
        .json_under("/api")
}

async fn served(schema: &str) -> Option<(Application, zeste::db::Db)> {
    let app = Application::new("Site", "1").with(site());
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    Some((app, db))
}

#[tokio::test]
async fn pages_in_their_languages() {
    let Some((app, db)) = served("pages_languages").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let get = |path: &'static str| {
        let client = client.clone();
        async move { client.get(path).unchecked().await }
    };
    // The language is the URL's; `ctx.langs()` that one, then the master.
    assert_eq!(get("/").await.text(), "home in fr");
    assert_eq!(get("/en").await.text(), "home in en,fr");
    assert_eq!(get("/es").await.text(), "home in es,fr");
    // Another form of the path: moved to the site's.
    assert_eq!(get("/es/").await.header("location"), Some("/es"));
    // A template: its words, its escaping, its URLs, its alternates.
    let page = get("/en/cosmetic-ingredient/talc").await;
    assert_eq!(page.status(), 200);
    assert_eq!(
        page.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    let html = page.text();
    assert!(html.contains(r#"<html lang="en">"#), "{html}");
    assert!(
        html.contains("<h1>Ingredient: &#60;talc&#62;</h1>"),
        "{html}"
    );
    assert!(html.contains(r#"<a href="/en">home</a>"#), "{html}");
    for alternate in [
        r#"hreflang="fr" href="/ingredient-cosmetique/talc""#,
        r#"hreflang="en" href="/en/cosmetic-ingredient/talc""#,
        r#"hreflang="es" href="/es/ingrediente/talc""#,
    ] {
        assert!(html.contains(alternate), "{alternate}\n{html}");
    }
    assert!(
        get("/ingredient-cosmetique/talc")
            .await
            .text()
            .contains("Ingrédient")
    );
    // A segment encoded, decoded.
    assert!(
        get("/es/ingrediente/mica%20fina")
            .await
            .text()
            .contains("&#60;mica fina&#62;")
    );
}

#[tokio::test]
async fn errors_and_redirects_are_pages() {
    let Some((app, db)) = served("pages_errors").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let answer = |path: &'static str| {
        let client = client.clone();
        async move {
            let a = client.get(path).unchecked().await;
            (a.status(), a.text())
        }
    };
    // A path no page serves: the 404 page, in its prefix's language.
    assert_eq!(
        answer("/en/nothing/here").await,
        (404, "404 (en)".to_owned())
    );
    assert_eq!(answer("/nothing").await, (404, "404 (fr)".to_owned()));
    // A page that says so; a segment that does not parse.
    assert_eq!(
        answer("/es/ingrediente/missing").await,
        (404, "404 (es)".to_owned())
    );
    assert_eq!(answer("/n/abc").await, (404, "404 (fr)".to_owned()));
    // A failure: the 500 page.
    assert_eq!(answer("/en/n/0").await, (500, "500 (en): zero".to_owned()));
    // A redirection, in the page's language.
    let moved = client.get("/en/n/1").unchecked().await;
    assert_eq!(
        (moved.status(), moved.header("location")),
        (302, Some("/en/n/2"))
    );
    assert_eq!(answer("/en/n/2").await, (200, "number 2".to_owned()));
    // A page read with GET, posted to: 405, saying what it has.
    let posted = client.post("/n/2").unchecked().await;
    assert_eq!(
        (posted.status(), posted.header("allow")),
        (405, Some("GET, HEAD"))
    );
    // Another method than a page's: 405 too; on no page's path, 404.
    let put = client.put("/n/2").unchecked().await;
    assert_eq!(
        (put.status(), put.header("allow")),
        (405, Some("GET, HEAD"))
    );
    assert_eq!(client.delete("/nothing").unchecked().await.status(), 404);
    // HEAD: the GET page's status and headers, its length, no body.
    let head = client.head("/en/n/2").unchecked().await;
    assert_eq!((head.status(), head.text()), (200, String::new()));
    assert_eq!(head.header("content-length"), Some("8"));
    assert_eq!(
        head.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(client.head("/en/n/0").unchecked().await.status(), 500);
    // A status with its own page; another, the error page.
    assert_eq!(answer("/en/n/3").await, (403, "forbidden (en)".to_owned()));
    assert_eq!(
        answer("/n/4").await,
        (410, "410 (fr): status 410".to_owned())
    );
}

#[tokio::test]
async fn errors_in_json_for_who_asks_json() {
    let Some((app, db)) = served("pages_errors_json").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let asked = |path: &'static str, accept: &'static str| {
        let client = client.clone();
        async move { client.get(path).header("accept", accept).unchecked().await }
    };
    let json = "application/json";
    let missing = asked("/en/nothing", json).await;
    assert_eq!(missing.status(), 404);
    assert_eq!(
        missing.json(),
        serde_json::json!({ "detail": "Not found." })
    );
    assert_eq!(missing.header("vary"), Some("Accept"));
    // A French page (the master, at the root): zeste's sentence in French.
    let refused = asked("/n/3", json).await;
    assert_eq!(
        (refused.status(), refused.json()["detail"].clone()),
        (
            403,
            "Vous n'avez pas la permission d'effectuer cette action.".into()
        )
    );
    let gone = asked("/n/4", "application/problem+json, text/html;q=0.5").await;
    assert_eq!(
        (gone.status(), gone.json()),
        (410, serde_json::json!({ "detail": "Gone." }))
    );
    let failed = asked("/n/0", json).await;
    assert_eq!(
        (failed.status(), failed.json()),
        (500, serde_json::json!({ "detail": "Server error." }))
    );
    // A browser's `Accept`: the pages.
    let browser = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";
    assert_eq!(asked("/en/nothing", browser).await.text(), "404 (en)");
    assert_eq!(asked("/en/nothing", "*/*").await.text(), "404 (en)");
    // HTML first, JSON as much: the first named.
    let both = asked("/en/nothing", "text/html, application/json").await;
    assert_eq!(both.text(), "404 (en)");
    // Under `json_under`: JSON whatever `Accept` says; a path without a
    // language's prefix is the master's, French.
    let api = client.get("/api/nothing").unchecked().await;
    assert_eq!(
        (api.status(), api.json()["detail"].clone()),
        (404, "Pas trouvé.".into())
    );
}

#[tokio::test]
async fn axum_and_actix_serve_the_pages() {
    use axum::body::Body;
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let Some((app, db)) = served("pages_servers").await else {
        return;
    };
    let state = app.state(db);
    let request = axum::http::Request::builder()
        .uri("/en/cosmetic-ingredient/talc")
        .body(Body::empty())
        .unwrap();
    let res = app.router(state.clone()).oneshot(request).await.unwrap();
    assert_eq!(res.status(), 200);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&body).contains("Ingredient"));

    use actix_web::{App, test, web};
    let service = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(|cfg| app.configure(cfg)),
    )
    .await;
    let res = test::call_service(
        &service,
        test::TestRequest::get().uri("/es/n/7").to_request(),
    )
    .await;
    assert_eq!(res.status().as_u16(), 200);
    let head = test::TestRequest::default()
        .method(actix_web::http::Method::HEAD)
        .uri("/es/n/7")
        .to_request();
    assert_eq!(
        test::call_service(&service, head).await.status().as_u16(),
        200
    );
    let missing =
        test::call_service(&service, test::TestRequest::get().uri("/es/x").to_request()).await;
    assert_eq!(missing.status().as_u16(), 404);
}

#[test]
fn zeste_check_says_what_a_site_misses() {
    let site = Pages::<Lang>::new()
        .page(
            Page::get("a")
                .path(Lang::Fr, "a/{x}")
                .path(Lang::En, "a/{y}")
                .to(home),
        )
        .page(Page::get("b").every_path("a/{z}").to(home))
        .page(Page::get("b").every_path("b"))
        .status_page(302, |_, _| async { Html::of("moved") })
        .page(
            Page::get("c")
                .every_path("c")
                .cached(std::time::Duration::from_secs(60))
                .by(zeste::cache::By::Mode)
                .to(home),
        );
    let app = Application::new("Site", "1").with(site);
    let problems = app.plugin_problems().join("\n");
    // A language without a path: the master's, warned of, not refused.
    let warnings = app.plugin_warnings().join("\n");
    assert!(
        warnings.contains(
            "the page `a` has no path in `es`: served at the master's (`a/{x}`); \
             `.path(Lang::…, \"…\")` for each language, or `.every_path(\"…\")`"
        ),
        "{warnings}"
    );
    assert!(!problems.contains("no path in `es`"), "{problems}");
    // Without the master's path, a page is refused.
    let orphan = Pages::<Lang>::new().page(Page::get("d").path(Lang::En, "d").to(home));
    let orphan = Application::new("Site", "1").with(orphan).plugin_problems();
    assert!(
        orphan
            .join("\n")
            .contains("the page `d` has no path in `fr`"),
        "{orphan:?}"
    );
    for said in [
        "the page `a` has other segments in `en` (y) than in `fr` (x)",
        "the pages `a` and `b` have one path, `/a/{}`",
        "2 pages are named `b`",
        "the page `b` has no handler",
        "the page `c` is kept by mode: a page has no rule",
        "the site's page for 302: an error page is for a status from 400 to 599",
    ] {
        assert!(problems.contains(said), "{said}\n---\n{problems}");
    }
}

#[tokio::test]
async fn assets_from_a_folder() {
    use zeste::pages::Assets;
    let folder = std::env::temp_dir().join(format!("zeste-assets-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("assets")).unwrap();
    std::fs::write(folder.join("assets/app-3f2a.js"), "console.log(1)").unwrap();
    std::fs::write(folder.join("index.html"), "<div id=app></div>").unwrap();
    let app = Application::new("Front", "1")
        .with(Assets::folder("/assets", folder.join("assets")))
        .with(Assets::folder("/app", &folder).spa("index.html"));
    let Some(db) = zeste::testing::fresh_schema(&app, "pages_assets").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let js = client.get("/assets/app-3f2a.js").unchecked().await;
    assert_eq!(js.status(), 200);
    assert_eq!(js.text(), "console.log(1)");
    assert_eq!(
        js.header("content-type"),
        Some("text/javascript; charset=utf-8")
    );
    assert_eq!(
        js.header("cache-control"),
        Some("public, max-age=31536000, immutable")
    );
    let etag = js.header("etag").unwrap().to_owned();
    let again = client
        .get("/assets/app-3f2a.js")
        .header("if-none-match", &etag)
        .unchecked()
        .await;
    assert_eq!((again.status(), again.text()), (304, String::new()));
    let head = client.head("/assets/app-3f2a.js").unchecked().await;
    assert_eq!((head.status(), head.text()), (200, String::new()));
    assert_eq!(head.header("content-length"), Some("14"));
    assert_eq!(
        client.get("/assets/nothing.js").unchecked().await.status(),
        404
    );
    assert_eq!(
        client
            .get("/assets/../index.html")
            .unchecked()
            .await
            .status(),
        404
    );
    // An SPA: its routes answer its index, never kept.
    let route = client.get("/app/orders/12").unchecked().await;
    assert_eq!(
        (route.status(), route.text()),
        (200, "<div id=app></div>".to_owned())
    );
    assert_eq!(route.header("cache-control"), Some("no-cache"));
    std::fs::remove_dir_all(folder).ok();
}

mod kept {
    use std::time::Duration;

    use zeste::Application;
    use zeste::pages::{Html, Page, PageCall, PageError, Pages};
    use zeste::prelude::*;
    use zeste::testing::Client;

    use super::Lang;

    #[derive(Debug, Clone, Model)]
    #[model(table = "pc_item")]
    pub struct Item {
        pub id: ItemId,
        pub name: String,
    }

    async fn items(page: PageCall<Lang>) -> Result<Html, PageError> {
        let names: Vec<String> = page
            .ctx
            .db
            .all(&Query::<Item>::new().order_by([Item::id().asc()]))
            .await?
            .into_iter()
            .map(|i| i.name)
            .collect();
        let sort = page.query("sort").unwrap_or("none").to_owned();
        Html::of(format!("{} ({sort})", names.join(", ")))
    }

    async fn mine(page: PageCall<Lang>) -> Result<Html, PageError> {
        Html::of(format!("yours: {}", page.ctx.user.is_some()))
    }

    /// How many times the menu was made.
    static MENUS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    #[derive(askama::Template)]
    #[template(
        ext = "html",
        source = "<ul>{% for n in names %}<li>{{ n }}</li>{% endfor %}</ul>"
    )]
    struct Menu {
        names: Vec<String>,
    }

    #[derive(askama::Template)]
    #[template(ext = "html", source = "<nav>{{ menu }}</nav><p>{{ who }}</p>")]
    struct Account {
        menu: zeste::pages::Fragment,
        who: String,
    }

    /// The menu, the same for all, kept: its tables recorded (no
    /// `reads`).
    async fn menu(page: &PageCall<Lang>) -> Result<zeste::pages::Fragment, PageError> {
        page.fragment("menu", Duration::from_secs(600))
            .everywhere()
            .tag("menu")
            .html(async || {
                MENUS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let query = Query::<Item>::new().order_by([Item::id().asc()]);
                let items = page.ctx.db.all(&query).await?;
                let names = items.into_iter().map(|i| i.name).collect();
                Ok(Menu { names })
            })
            .await
    }

    /// How many times the frame around the menu was made.
    static FRAMES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// A piece kept with the menu inside: it reads nothing itself.
    async fn framed(page: PageCall<Lang>) -> Result<Html, PageError> {
        // Its page's: no `everywhere`; another page's frame is another.
        let frame = page
            .fragment("frame", Duration::from_secs(600))
            .html(async || {
                FRAMES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let n: u32 = page.segment("n")?;
                Ok(format!("<main n={n}>{}</main>", menu(&page).await?))
            })
            .await?;
        Html::of(frame)
    }

    /// How many times the slow piece was made.
    static SLOWS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// A piece long to make.
    async fn slow(page: PageCall<Lang>) -> Result<Html, PageError> {
        let piece = page
            .fragment("slow", Duration::from_secs(600))
            .html(async || {
                SLOWS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(100)).await;
                Ok("slow")
            })
            .await?;
        Html::of(piece)
    }

    /// A page of its reader's whose menu, the same for all, is kept.
    async fn account(page: PageCall<Lang>) -> Result<Html, PageError> {
        let menu = menu(&page).await?;
        let who = page.ctx.user.as_ref().map(|u| u.id.to_string());
        Html::of(Account {
            menu,
            who: who.unwrap_or_default(),
        })
    }

    async fn hello(page: PageCall<Lang>) -> Result<Html, PageError> {
        let who = page.ctx.user.as_ref().map(|u| u.id.to_string());
        Html::of(format!("hello {}", who.as_deref().unwrap_or("you")))
    }

    fn app() -> Application {
        Application::new("Kept", "1")
            .with(zeste::cache::Cache::memory())
            .with(
                Pages::<Lang>::new()
                    .page(
                        Page::get("items")
                            .every_path("items")
                            .cached(Duration::from_secs(600))
                            .to(items),
                    )
                    .page(Page::get("mine").every_path("mine").personal().to(mine))
                    .page(
                        Page::get("account")
                            .every_path("account")
                            .personal()
                            .to(account),
                    )
                    .page(Page::get("slow").every_path("slow").personal().to(slow))
                    .page(
                        Page::get("framed")
                            .every_path("framed/{n}")
                            .personal()
                            .to(framed),
                    )
                    .page(
                        Page::get("hello")
                            .every_path("hello")
                            .cached(Duration::from_secs(600))
                            .by(zeste::cache::By::User)
                            .to(hello),
                    ),
            )
    }

    /// A user of id `id`, in no group.
    fn user(id: i64) -> zeste::api::Identity {
        zeste::api::Identity {
            id: id.into(),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn a_fragment_kept_for_everyone() {
        use std::sync::atomic::Ordering::SeqCst;
        let app = app();
        let Some(db) = zeste::testing::fresh_schema(&app, "pages_fragment").await else {
            return;
        };
        db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Item>()]))
            .await
            .unwrap();
        let insert = |id: i64, name: &'static str| {
            Insert::<Item>::new()
                .value(Item::id(), ItemId::new(id))
                .value(Item::name(), name)
        };
        db.insert(&insert(1, "<talc>")).await.unwrap();
        let client = Client::new(&app, &db);
        let (before, frames) = (MENUS.load(SeqCst), FRAMES.load(SeqCst));
        let seven = client
            .as_identity(user(7))
            .get("/account")
            .unchecked()
            .await;
        // Its HTML as the menu's template made it: escaped once.
        assert_eq!(
            seven.text(),
            "<nav><ul><li>&#60;talc&#62;</li></ul></nav><p>7</p>"
        );
        let eight = client
            .as_identity(user(8))
            .get("/account")
            .unchecked()
            .await;
        assert_eq!(
            eight.text(),
            "<nav><ul><li>&#60;talc&#62;</li></ul></nav><p>8</p>"
        );
        assert_eq!(MENUS.load(SeqCst) - before, 1, "made once for both");
        // The menu inside a frame: taken from the store, its tables told
        // to the frame.
        let framed = client.get("/framed/1").unchecked().await;
        assert_eq!(
            framed.text(),
            "<main n=1><ul><li>&#60;talc&#62;</li></ul></main>"
        );
        let again = client.get("/framed/1").unchecked().await;
        assert_eq!(again.text(), framed.text());
        assert_eq!(
            (MENUS.load(SeqCst) - before, FRAMES.load(SeqCst) - frames),
            (1, 1)
        );
        // The page's segments are in a frame's key: another one.
        let other = client.get("/framed/2").unchecked().await;
        assert!(other.text().starts_with("<main n=2>"), "{}", other.text());
        assert_eq!(FRAMES.load(SeqCst) - frames, 2);
        // A write to a table it reads: made again.
        db.insert(&insert(2, "mica")).await.unwrap();
        let again = client
            .as_identity(user(7))
            .get("/account")
            .unchecked()
            .await;
        assert!(again.text().contains("<li>mica</li>"), "{}", again.text());
        assert_eq!(MENUS.load(SeqCst) - before, 2);
        // The frame, which read nothing itself, is stale too.
        let framed = client.get("/framed/1").unchecked().await;
        assert!(framed.text().contains("<li>mica</li>"), "{}", framed.text());
        assert_eq!(FRAMES.load(SeqCst) - frames, 3);
        // A tag touched: the menu made again, and the frame that holds it.
        let cache = client
            .state()
            .services
            .get::<zeste::cache::Cache>()
            .unwrap();
        cache.touch("menu").await;
        let framed = client.get("/framed/1").unchecked().await;
        assert!(framed.text().contains("<li>mica</li>"), "{}", framed.text());
        assert_eq!(
            (MENUS.load(SeqCst) - before, FRAMES.load(SeqCst) - frames),
            (3, 4)
        );
    }

    #[tokio::test]
    async fn a_piece_made_once_for_requests_at_once() {
        let app = app();
        let Some(db) = zeste::testing::fresh_schema(&app, "pages_slow").await else {
            return;
        };
        let client = Client::new(&app, &db);
        let mut calls = tokio::task::JoinSet::new();
        for _ in 0..10 {
            let client = client.clone();
            calls.spawn(async move { client.get("/slow").unchecked().await.text() });
        }
        while let Some(text) = calls.join_next().await {
            assert_eq!(text.unwrap(), "slow");
        }
        assert_eq!(SLOWS.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_page_kept_per_user() {
        let app = app();
        let Some(db) = zeste::testing::fresh_schema(&app, "pages_kept_by").await else {
            return;
        };
        let client = Client::new(&app, &db);
        let (seven, eight) = (client.as_identity(user(7)), client.as_identity(user(8)));
        let first = seven.get("/hello").unchecked().await;
        assert_eq!(
            (first.text(), first.header("x-zeste-cache")),
            ("hello 7".to_owned(), Some("miss"))
        );
        // The browser's only: no CDN keeps it.
        assert_eq!(first.header("cache-control"), Some("private, no-cache"));
        assert!(first.header("etag").is_some());
        let again = seven.get("/hello").unchecked().await;
        assert_eq!(again.header("x-zeste-cache"), Some("hit"));
        // Another user: his own page.
        let his = eight.get("/hello").unchecked().await;
        assert_eq!(
            (his.text(), his.header("x-zeste-cache")),
            ("hello 8".to_owned(), Some("miss"))
        );
        let anonymous = client.get("/hello").unchecked().await;
        assert_eq!(anonymous.text(), "hello you");
    }

    #[tokio::test]
    async fn a_page_kept_until_a_table_it_reads_is_written() {
        let app = app();
        let Some(db) = zeste::testing::fresh_schema(&app, "pages_kept").await else {
            return;
        };
        db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Item>()]))
            .await
            .unwrap();
        db.insert(
            &Insert::<Item>::new()
                .value(Item::id(), ItemId::new(1))
                .value(Item::name(), "talc"),
        )
        .await
        .unwrap();
        let client = Client::new(&app, &db);
        let first = client.get("/en/items").unchecked().await;
        assert_eq!(first.text(), "talc (none)");
        assert_eq!(first.header("x-zeste-cache"), Some("miss"));
        assert_eq!(
            first.header("cache-control"),
            Some("public, max-age=0, s-maxage=600, stale-while-revalidate=600")
        );
        let etag = first.header("etag").unwrap().to_owned();
        // Kept; a tracking parameter is not another page.
        let again = client
            .get("/en/items?utm_source=mail&fbclid=x")
            .unchecked()
            .await;
        assert_eq!(
            (again.header("x-zeste-cache"), again.text()),
            (Some("hit"), "talc (none)".to_owned())
        );
        // Another parameter is another page.
        let sorted = client.get("/en/items?sort=name").unchecked().await;
        assert_eq!(
            (sorted.header("x-zeste-cache"), sorted.text()),
            (Some("miss"), "talc (name)".to_owned())
        );
        // The browser's copy: a 304.
        let current = client
            .get("/en/items")
            .header("if-none-match", &etag)
            .unchecked()
            .await;
        assert_eq!(current.status(), 304);
        // A write to the table: stale everywhere.
        db.insert(
            &Insert::<Item>::new()
                .value(Item::id(), ItemId::new(2))
                .value(Item::name(), "mica"),
        )
        .await
        .unwrap();
        let fresh = client.get("/en/items").unchecked().await;
        assert_eq!(
            (fresh.header("x-zeste-cache"), fresh.text()),
            (Some("miss"), "talc, mica (none)".to_owned())
        );
        // Another language is another page.
        assert_eq!(
            client
                .get("/items")
                .unchecked()
                .await
                .header("x-zeste-cache"),
            Some("miss")
        );
        // A personal page: never kept.
        let mine = client.get("/mine").unchecked().await;
        assert_eq!(mine.header("cache-control"), Some("private, no-store"));
        assert_eq!(mine.header("x-zeste-cache"), None);
        // An error: not kept.
        let missing = client.get("/en/nothing").unchecked().await;
        assert_eq!(missing.header("x-zeste-cache"), None);
    }
}

mod xml_and_redirects {
    use jiff::Timestamp;
    use zeste::Application;
    use zeste::pages::{
        Feed, Html, Item, Page, PageCall, PageError, Pages, Redirects, Sitemap, SitemapIndex,
        SitemapUrl,
    };
    use zeste::testing::Client;

    use super::Lang;

    async fn feed(page: PageCall<Lang>) -> Result<Html, PageError> {
        let link = page.absolute(&page.url("home", &[]));
        let item = Item {
            title: "Talc & mica".to_owned(),
            link: page.absolute(&page.url("article", &[("slug", &"talc")])),
            description: "<b>news</b>".to_owned(),
            published: "2026-12-08T21:10:00Z".parse::<Timestamp>().unwrap(),
        };
        Ok(Feed::new("News", &link, "The news")
            .language(page.lang().code())
            .item(item)
            .html())
    }

    async fn index(page: PageCall<Lang>) -> Result<Html, PageError> {
        let parts = SitemapIndex::parts(120_000);
        let mut index = SitemapIndex::new();
        for n in 1..=parts {
            index = index.sitemap(
                &page.absolute(&page.url("sitemap_part", &[("n", &n)])),
                None,
            );
        }
        Ok(index.html())
    }

    async fn part(page: PageCall<Lang>) -> Result<Html, PageError> {
        let n: usize = page.segment("n")?;
        let url = SitemapUrl {
            loc: page.absolute(&page.url("article", &[("slug", &format!("a{n}"))])),
            modified: Some("2026-12-01T00:00:00Z".parse::<Timestamp>().unwrap()),
            alternates: Lang::ALL
                .iter()
                .map(|l| {
                    (
                        l.code().to_owned(),
                        page.absolute(&page.url_in(*l, "article", &[("slug", &format!("a{n}"))])),
                    )
                })
                .collect(),
        };
        Ok(Sitemap::new().url(url).html())
    }

    async fn article(page: PageCall<Lang>) -> Result<Html, PageError> {
        let slug: String = page.segment("slug")?;
        match slug.as_str() {
            "old" => Err(PageError::NotFound),
            _ => Html::of(slug),
        }
    }

    use zeste::i18n::Language;

    fn app() -> Application {
        Application::new("Xml", "1").with(Redirects::new()).with(
            Pages::<Lang>::new()
                .origin("https://site.example")
                .page(Page::get("home").every_path("").to(article))
                .page(Page::get("article").every_path("a/{slug}").to(article))
                .page(Page::get("feed").every_path("feed.xml").to(feed))
                .page(Page::get("sitemap").every_path("sitemap.xml").to(index))
                .page(Page::get("sitemap_part").every_path("sitemap/{n}").to(part)),
        )
    }

    #[tokio::test]
    async fn feeds_sitemaps_and_redirects() {
        let app = app();
        let Some(db) = zeste::testing::fresh_schema(&app, "pages_xml").await else {
            return;
        };
        let client = Client::new(&app, &db);
        let feed = client.get("/en/feed.xml").unchecked().await;
        assert_eq!(
            feed.header("content-type"),
            Some("application/rss+xml; charset=utf-8")
        );
        let xml = feed.text();
        assert!(xml.contains("<title>Talc &amp; mica</title>"), "{xml}");
        assert!(
            xml.contains("<link>https://site.example/en/a/talc</link>"),
            "{xml}"
        );
        assert!(
            xml.contains("<description>&lt;b&gt;news&lt;/b&gt;</description>"),
            "{xml}"
        );
        assert!(
            xml.contains("<pubDate>Tue, 8 Dec 2026 21:10:00 +0000</pubDate>"),
            "{xml}"
        );
        assert!(xml.contains("<language>en</language>"), "{xml}");
        // An index of three sitemaps (120,000 URLs), each with its languages.
        let index = client.get("/sitemap.xml").unchecked().await.text();
        assert_eq!(index.matches("<sitemap>").count(), 3, "{index}");
        assert!(
            index.contains("<loc>https://site.example/sitemap/3</loc>"),
            "{index}"
        );
        let part = client.get("/sitemap/2").unchecked().await;
        assert_eq!(
            part.header("content-type"),
            Some("application/xml; charset=utf-8")
        );
        let part = part.text();
        assert!(
            part.contains("<loc>https://site.example/a/a2</loc><lastmod>2026-12-01</lastmod>"),
            "{part}"
        );
        assert!(
            part.contains(
                r#"<xhtml:link rel="alternate" hreflang="es" href="https://site.example/es/a/a2"/>"#
            ),
            "{part}"
        );

        // The redirects: a gone section, a slug that changed; read again
        // after `forget`.
        db.execute_sql(
            "INSERT INTO zeste_redirect (id, target, status) VALUES
             ('/forum/topic/1', NULL, 301), ('/en/a/old', '/en/a/new', 301), ('/tmp', '/a/x', 302)",
            &[],
        )
        .await
        .unwrap();
        app.services().get::<Redirects>().unwrap().forget();
        let gone = client.get("/forum/topic/1").unchecked().await;
        assert_eq!(gone.status(), 410);
        let moved = client.get("/en/a/old").unchecked().await;
        assert_eq!(
            (moved.status(), moved.header("location")),
            (301, Some("/en/a/new"))
        );
        let tmp = client.get("/tmp/").unchecked().await;
        assert_eq!((tmp.status(), tmp.header("location")), (302, Some("/a/x")));
        // A page that answers is not redirected; another 404 stays one.
        assert_eq!(client.get("/en/a/new").unchecked().await.text(), "new");
        assert_eq!(client.get("/nothing").unchecked().await.status(), 404);
    }
}

/// A JSON error worded by the application, in the path's language;
/// DRF's English sentence where it says nothing.
#[tokio::test]
async fn json_errors_in_the_sites_words() {
    let site = site().json_detail(|status, lang| match (status, lang) {
        (404, Lang::Fr) => Some("Page introuvable.".to_owned()),
        (404, Lang::Es) => Some("Página no encontrada.".to_owned()),
        _ => None,
    });
    let app = Application::new("Site", "1").with(site);
    let Some(db) = zeste::testing::fresh_schema(&app, "pages_json_words").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let json = |path: &'static str| {
        let client = client.clone();
        async move {
            let a = client
                .get(path)
                .header("accept", "application/json")
                .unchecked()
                .await;
            (a.status(), a.json()["detail"].clone())
        }
    };
    assert_eq!(json("/nothing").await, (404, "Page introuvable.".into()));
    assert_eq!(
        json("/es/nada").await,
        (404, "Página no encontrada.".into())
    );
    assert_eq!(json("/en/nothing").await, (404, "Not found.".into()));
    // Not worded by the site: zeste's sentence, in the page's language.
    assert_eq!(
        json("/n/3").await,
        (
            403,
            "Vous n'avez pas la permission d'effectuer cette action.".into()
        )
    );
}
