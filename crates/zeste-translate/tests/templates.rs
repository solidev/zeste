//! `tr!` in an askama template (`tests/templates/shelf.html`): askama
//! passes a Rust macro of an expression through as it is, a field named
//! `self.x` there, a loop's variable by its name; the text escaped as any
//! value, an id's HTML written with `|safe`. Rendered alone, then through
//! a page of a site in three languages.

use askama::Template;
use zeste::Application;
use zeste::pages::{Html, Page, PageCall, PageError, Pages};
use zeste::testing::Client;
use zeste::translate::{HasLanguage, tr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

/// The shelf: its page (what says the language), what is left of each
/// bread.
#[derive(Template, HasLanguage)]
#[template(path = "shelf.html")]
struct Shelf<'a> {
    page: &'a PageCall<Lang>,
    lefts: Vec<u32>,
}

/// The same template, given a language alone.
#[derive(Template, HasLanguage)]
#[template(path = "shelf.html")]
struct Alone {
    #[language]
    page: Lang,
    lefts: Vec<u32>,
}

#[test]
fn a_template_in_each_language() {
    let html = Alone {
        page: Lang::En,
        lefts: vec![1, 2],
    }
    .render()
    .unwrap();
    assert!(html.contains("<h1>Title &#60;b&#62;</h1>"), "{html}");
    assert!(
        html.contains("<li>1 bread left</li>\n  <li>2 breads left</li>"),
        "{html}"
    );
    assert!(html.contains("and a <em>second</em>."), "{html}");
    let html = Alone {
        page: Lang::Fr,
        lefts: vec![0],
    }
    .render()
    .unwrap();
    assert!(html.contains("<h1>Titre &#60;b&#62;</h1>"), "{html}");
    assert!(html.contains("<li>0 pain restant</li>"), "{html}");
}

async fn shelf(page: PageCall<Lang>) -> Result<Html, PageError> {
    Html::of(Shelf {
        page: &page,
        lefts: vec![5],
    })
}

fn site() -> Pages<Lang> {
    Pages::new().page(
        Page::get("shelf")
            .path(Lang::Fr, "rayon")
            .path(Lang::En, "shelf")
            .path(Lang::Es, "estante")
            .to(shelf),
    )
}

#[tokio::test]
async fn a_page_in_its_url_s_language() {
    let app = Application::new("Bakery", "1").with(site());
    let Some(db) = zeste::testing::fresh_schema(&app, "translate_templates").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let fr = client.get("/rayon").await.text();
    assert!(fr.contains("<li>5 pains restants</li>"), "{fr}");
    let en = client.get("/en/shelf").await.text();
    assert!(en.contains("<h1>Title &#60;b&#62;</h1>"), "{en}");
    assert!(en.contains("<li>5 breads left</li>"), "{en}");
    let es = client.get("/es/estante").await.text();
    assert!(es.contains("<li>5 panes restantes</li>"), "{es}");
    assert!(
        es.contains("<h1>Titre &#60;b&#62;</h1>"),
        "the master's: {es}"
    );
    assert!(es.contains("<section>Un primer párrafo.</section>"), "{es}");
}
