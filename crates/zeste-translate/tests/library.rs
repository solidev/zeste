//! A library's catalogue (`tests/library`, `source_language = "en"`,
//! French only) used from an application of three languages, French the
//! master: matched by code, Spanish shows the library's English.

use zeste::translate::Translate;
use zeste_translate_library::{Notice, greeting, shelf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

#[test]
fn a_library_translates_by_code() {
    assert_eq!(greeting(Lang::Fr, "Ada"), "Bonjour Ada");
    assert_eq!(greeting(Lang::En, "Ada"), "Hello Ada");
    assert_eq!(
        greeting(Lang::Es, "Ada"),
        "Hello Ada",
        "not translated: its master's"
    );
    assert_eq!(shelf(Lang::Fr), "Rayon");
    assert_eq!(Notice::Left { n: 0 }.text(Lang::Fr), "0 livre restant");
    assert_eq!(Notice::Left { n: 2 }.text(Lang::Es), "2 books left");
}

#[test]
fn a_request_s_language_by_its_code() {
    let db = zeste::db::Db::connect("postgres://nobody@127.0.0.1:1/none").expect("a pool");
    let ctx = zeste::api::Ctx::new(db, None);
    assert_eq!(shelf(&ctx), "Shelf", "no languages: the library's master");
    let mut services = zeste::api::plugin::Services::default();
    services.insert(zeste::api::langs::RequestLanguages {
        codes: <Lang as zeste::i18n::Language>::CODES,
        user: None,
    });
    let ctx = ctx.with_services(services).with_langs(Lang::Fr);
    assert_eq!(shelf(&ctx), "Rayon");
}
