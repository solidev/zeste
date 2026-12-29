//! A site in one language (`zeste::pages` without `i18n`): `PageCall`,
//! `Pages::new()` with no language type, templates in files
//! beside this file (`tests/bakery/`, `#[zeste::template]`): a layout extended,
//! a block's `super()`, an include, a macro imported, a filter of the
//! application's, a loop's `cycle` and `else`; a fragment; a form posted,
//! its errors shown, then a redirection; `zeste check` on a page without a
//! path. The book's "Pages" quotes it.
#![cfg(all(feature = "testing", feature = "pages"))]

use std::time::Duration;

use askama::Template;
use zeste::Application;
use zeste::pages::{Fragment, Html, Page, PageCall, PageError, Pages};
use zeste::testing::Client;

/// A bread of the bakery: the site reads no table, to stay short.
struct Bread {
    slug: &'static str,
    name: &'static str,
    cents: u32,
    organic: bool,
}

const BREADS: &[Bread] = &[
    Bread {
        slug: "baguette",
        name: "Baguette",
        cents: 120,
        organic: false,
    },
    Bread {
        slug: "complet",
        name: "Pain complet",
        cents: 350,
        organic: true,
    },
    Bread {
        slug: "seigle",
        name: "Seigle & noix",
        cents: 480,
        organic: true,
    },
];

/// The application's filters: askama looks for them in a `filters`
/// module where the template is derived.
mod filters {
    /// `{{ cents|euros }}`: `350` is `3,50 €`.
    #[askama::filter_fn]
    pub fn euros(cents: &u32, _: &dyn askama::Values) -> askama::Result<String> {
        Ok(format!("{},{:02} €", cents / 100, cents % 100))
    }
}

/// A line of the list, its URL written by the page.
struct Line {
    name: &'static str,
    url: String,
    cents: u32,
    organic: bool,
}

#[zeste::template("bakery/list.html")]
struct ListPage {
    menu: Fragment,
    breads: Vec<Line>,
}

#[zeste::template("bakery/menu.html")]
struct Menu {
    links: Vec<(&'static str, String)>,
}

/// The form's values as sent, and an error per field.
#[zeste::template("bakery/order.html")]
struct OrderPage {
    menu: Fragment,
    breads: Vec<Line>,
    action: String,
    name: String,
    count: String,
    errors: OrderErrors,
}

#[derive(Default)]
struct OrderErrors {
    name: Option<&'static str>,
    count: Option<&'static str>,
}

/// The menu, the same on every page: kept ten minutes with the cache
/// plugin, made each time without it.
async fn menu(page: &PageCall) -> Result<Fragment, PageError> {
    page.fragment("menu", Duration::from_secs(600))
        .everywhere()
        .html(async || {
            let links = vec![
                ("Accueil", page.url("home", &[])),
                ("Commander", page.url("order", &[])),
            ];
            Ok(Menu { links })
        })
        .await
}

fn lines(page: &PageCall) -> Vec<Line> {
    BREADS
        .iter()
        .map(|b| Line {
            name: b.name,
            url: page.url("bread", &[("slug", &b.slug)]),
            cents: b.cents,
            organic: b.organic,
        })
        .collect()
}

async fn home(page: PageCall) -> Result<Html, PageError> {
    let menu = menu(&page).await?;
    Html::of(ListPage {
        menu,
        breads: lines(&page),
    })
}

async fn bread(page: PageCall) -> Result<Html, PageError> {
    let slug: String = page.segment("slug")?;
    let bread = BREADS
        .iter()
        .find(|b| b.slug == slug)
        .ok_or(PageError::NotFound)?;
    Html::of(format!("<h1>{}</h1>", bread.name))
}

async fn order_form(page: PageCall) -> Result<Html, PageError> {
    order_page(&page, String::new(), String::new(), OrderErrors::default()).await
}

/// The form posted: its errors shown again with what was sent (422), or
/// the order taken and the reader sent home.
async fn order(page: PageCall) -> Result<Html, PageError> {
    let form = page.form();
    let mut errors = OrderErrors::default();
    if form.text("name").is_empty() {
        errors.name = Some("Votre nom, s'il vous plaît.");
    }
    match form.parsed::<u32>("count") {
        Some(Ok(1..=50)) => {}
        Some(_) => errors.count = Some("Entre 1 et 50 pains."),
        None => errors.count = Some("Combien de pains ?"),
    }
    if errors.name.is_none() && errors.count.is_none() {
        return Ok(Html::redirect(&page.url("home", &[])));
    }
    let (name, count) = (form.text("name").to_owned(), form.text("count").to_owned());
    Ok(order_page(&page, name, count, errors).await?.status(422))
}

async fn order_page(
    page: &PageCall,
    name: String,
    count: String,
    errors: OrderErrors,
) -> Result<Html, PageError> {
    Html::of(OrderPage {
        menu: menu(page).await?,
        breads: lines(page),
        action: page.url("order", &[]),
        name,
        count,
        errors,
    })
}

fn site() -> Pages {
    Pages::new()
        .page(Page::get("home").every_path("").to(home))
        .page(Page::get("bread").every_path("pain/{slug}").to(bread))
        .page(Page::get("order").every_path("commander").to(order_form))
        .page(Page::post("order_sent").every_path("commander").to(order))
}

async fn served(schema: &str) -> Option<(Application, zeste::db::Db)> {
    let app = Application::new("Bakery", "1").with(site());
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    Some((app, db))
}

#[test]
fn a_template_extends_its_layout() {
    let html = ListPage {
        menu: Fragment::default(),
        breads: vec![Line {
            name: "Seigle & noix",
            url: "/pain/seigle".to_owned(),
            cents: 480,
            organic: true,
        }],
    }
    .render()
    .unwrap();
    // The block's own title, then the layout's (`super()`).
    assert!(
        html.contains("<title>Nos pains · La boulangerie</title>"),
        "{html}"
    );
    // Escaped; the macro and the filter; the loop's `cycle`.
    assert!(html.contains("Seigle &#38; noix"), "{html}");
    assert!(
        html.contains(r#"<span class="price">4,80 €</span>"#),
        "{html}"
    );
    assert!(html.contains(r#"<li class="odd">"#), "{html}");
    // The include, `pluralize`.
    assert!(html.contains("<footer>1 pain</footer>"), "{html}");
    // The loop's `else`.
    let empty = ListPage {
        menu: Fragment::default(),
        breads: vec![],
    }
    .render()
    .unwrap();
    assert!(empty.contains("Plus de pain aujourd'hui."), "{empty}");
}

#[tokio::test]
async fn a_site_in_one_language() {
    let Some((app, db)) = served("pages_one").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let home = client.get("/").unchecked().await;
    assert_eq!(home.status(), 200);
    let html = home.text();
    assert!(
        html.contains(r#"<a href="/pain/complet">Pain complet</a>"#),
        "{html}"
    );
    assert!(
        html.contains(r#"<nav><a href="/">Accueil</a> | <a href="/commander">Commander</a>"#),
        "{html}"
    );
    assert!(html.contains("<footer>3 pains</footer>"), "{html}");
    assert_eq!(
        client.get("/pain/seigle").unchecked().await.text(),
        "<h1>Seigle & noix</h1>"
    );
    assert_eq!(client.get("/pain/brioche").unchecked().await.status(), 404);
    assert_eq!(
        client.get("/en/pain/seigle").unchecked().await.status(),
        404
    );
}

#[tokio::test]
async fn a_form_posted_to_a_page() {
    let Some((app, db)) = served("pages_one_form").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let post = |body: &'static str| {
        let client = client.clone();
        async move {
            client
                .post("/commander")
                .body("application/x-www-form-urlencoded", body)
                .unchecked()
                .await
        }
    };
    let wrong = post("name=+&count=99").await;
    assert_eq!(wrong.status(), 422);
    let html = wrong.text();
    assert!(html.contains("Votre nom, s&#39;il vous plaît."), "{html}");
    assert!(
        html.contains(r#"<input name="count" value="99">"#),
        "{html}"
    );
    assert!(html.contains("Entre 1 et 50 pains."), "{html}");
    let taken = post("name=Jeanne+D.&count=3").await;
    assert_eq!((taken.status(), taken.header("location")), (302, Some("/")));
}

#[test]
fn a_page_without_its_path() {
    let app = Application::new("Bakery", "1").with(Pages::new().page(Page::get("lost").to(home)));
    let problems = app.plugin_problems().join("\n");
    assert!(
        problems.contains("the page `lost` has no path: `.every_path(\"…\")`"),
        "{problems}"
    );
}
