//! `tr!` in each of its forms, in the three languages of zeste's workspace
//! (`fr`, the master, `en`, `es`), from this crate's `locale/`.

use zeste::translate::{HasLanguage, tr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

use Lang::{En, Es, Fr};

#[test]
fn a_text_in_each_language() {
    let title: &'static str = tr!(En, "Ingrédients");
    assert_eq!(title, "Ingredients");
    assert_eq!(tr!(Es, "Ingrédients"), "Ingredientes");
    assert_eq!(tr!(Fr, "Ingrédients"), "Ingrédients");
}

#[test]
fn a_translation_missing_or_fuzzy_shows_the_master_s_text() {
    assert_eq!(
        tr!(En, "Pas dans les catalogues"),
        "Pas dans les catalogues"
    );
    assert_eq!(tr!(Es, "Bonjour {name}", name = "Ada"), "Bonjour Ada");
    assert_eq!(tr!(En, "Brouillon"), "Brouillon");
}

#[test]
fn values_in_each_translation_s_order() {
    let name = String::from("Ada");
    let hello: String = tr!(En, "Bonjour {name}", name = name);
    assert_eq!(hello, "Hello Ada");
    assert_eq!(name, "Ada", "a value is borrowed, not moved");
    assert_eq!(tr!(Fr, "{a} puis {b}", a = 1, b = 2), "1 puis 2");
    assert_eq!(tr!(En, "{a} puis {b}", a = 1, b = 2), "2 after 1");
}

#[test]
fn braces_are_rust_s() {
    assert_eq!(tr!(En, "Accolades {{ et }}"), "Braces { and }");
    assert_eq!(tr!(Fr, "Accolades {{ et }}"), "Accolades { et }");
}

#[test]
fn a_plural_counted_in_each_language() {
    let forms = |lang: Lang| -> Vec<String> {
        [0u32, 1, 2, 5, 21]
            .iter()
            .map(|n| tr!(lang, "{n} pain restant", "{n} pains restants", n = n))
            .collect()
    };
    assert_eq!(
        forms(Fr),
        [
            "0 pain restant",
            "1 pain restant",
            "2 pains restants",
            "5 pains restants",
            "21 pains restants"
        ]
    );
    assert_eq!(
        forms(En),
        [
            "0 breads left",
            "1 bread left",
            "2 breads left",
            "5 breads left",
            "21 breads left"
        ]
    );
    assert_eq!(
        forms(Es),
        [
            "0 panes restantes",
            "1 pan restante",
            "2 panes restantes",
            "5 panes restantes",
            "21 panes restantes"
        ]
    );
}

#[test]
fn a_plural_whose_forms_do_not_name_the_count() {
    assert_eq!(
        tr!(En, "Un seul pain", "Plusieurs pains", count = 1),
        "One bread"
    );
    assert_eq!(
        tr!(En, "Un seul pain", "Plusieurs pains", count = -3i64),
        "Several breads"
    );
    assert_eq!(
        tr!(Fr, "Un seul pain", "Plusieurs pains", count = 0usize),
        "Un seul pain"
    );
}

#[test]
fn a_context() {
    assert_eq!(tr!(En, ctx = "mois", "Mai"), "May");
    assert_eq!(
        tr!(En, "Mai"),
        "Mai",
        "the text without its context is another"
    );
}

#[test]
fn a_long_text_by_its_id() {
    assert_eq!(
        tr!(Fr, id = "accueil.intro"),
        "Un premier paragraphe,\net un <em>second</em>."
    );
    assert_eq!(
        tr!(En, id = "accueil.intro"),
        "A first paragraph,\nand a <em>second</em>."
    );
    assert_eq!(tr!(Es, id = "accueil.intro"), "Un primer párrafo.");
    assert_eq!(
        tr!(Es, id = "accueil.bienvenue", name = "Ada"),
        "Bienvenue, Ada !"
    );
    assert_eq!(
        tr!(En, id = "accueil.bienvenue", name = "Ada"),
        "Welcome, Ada!"
    );
}

/// A template's struct: its page's language, by `#[language]`.
#[derive(HasLanguage)]
struct Template<'a> {
    #[language]
    shown_in: &'a Lang,
    title: &'static str,
}

/// A struct whose field is named `lang`.
#[derive(HasLanguage)]
struct Named {
    lang: Lang,
}

#[test]
fn what_says_the_language() {
    let template = Template {
        shown_in: &En,
        title: "x",
    };
    assert_eq!(tr!(template, "Ingrédients"), "Ingredients");
    assert_eq!(tr!(&template, "Ingrédients"), "Ingredients");
    assert_eq!(template.title, "x");
    assert_eq!(tr!(Named { lang: Es }, "Ingrédients"), "Ingredientes");
    let db = zeste::db::Db::connect("postgres://nobody@127.0.0.1:1/none").expect("a pool");
    let ctx = zeste::api::Ctx::new(db, None);
    assert_eq!(
        tr!(ctx, "Ingrédients"),
        "Ingrédients",
        "the master until a request sets them"
    );
    let ctx = ctx.with_langs(Es);
    assert_eq!(tr!(&ctx, "Ingrédients"), "Ingredientes");
}

#[test]
fn a_long_text_counted_by_its_id() {
    let late = |lang: Lang, n: u32| tr!(lang, id = "accueil.retard", n = n);
    assert_eq!(
        late(Fr, 0),
        "Vous avez 0 livre en retard.\nMerci de le rapporter."
    );
    assert_eq!(
        late(Fr, 2),
        "Vous avez 2 livres en retard.\nMerci de les rapporter."
    );
    assert_eq!(late(En, 1), "You have 1 book late.\nPlease bring it back.");
    assert_eq!(
        late(En, 0),
        "You have 0 books late.\nPlease bring them back."
    );
    assert_eq!(late(Es, 5), "Tiene 5 libros con retraso.");
    assert_eq!(
        tr!(En, id = "accueil.compte", count = 1),
        "Un seul lecteur.",
        "the master's"
    );
    assert_eq!(tr!(Es, id = "accueil.compte", count = 3), "3 lecteurs.");
}
