//! Two applications in one process, each translating zeste's messages
//! its own way: a library's call reads the translations of the
//! application its language comes with (a request's context), not a
//! process-wide table. A process of its own (the first application's is
//! the default of a bare languages' enum).

use zeste::api::{Ctx, Msg};
use zeste::query::translate::Translate;
use zeste::query::translate::library::{Entry, Libraries, Part, Text};

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

/// An application's translations: zeste's "Not found." in Spanish, as
/// `libraries!()` writes them (made here at run time).
fn spanish(text: &'static str) -> &'static Libraries {
    let parts: &'static [Part] = Box::leak(Box::new([Part::Lit(text)]));
    let entries: &'static [Entry] = Box::leak(Box::new([Entry {
        library: "zeste-api",
        code: "es",
        context: None,
        id: "Not found.",
        plural: None,
        key: zeste_po::key("zeste-api", None, "Not found."),
        text: Text::Single(parts),
    }]));
    Box::leak(Box::new(Libraries::new(entries)))
}

/// A context of `app`, its first language Spanish.
fn ctx(app: &zeste::Application) -> Ctx {
    let db = zeste::db::Db::connect("postgres://nobody@127.0.0.1:1/none").expect("a pool");
    Ctx::new(db, None)
        .with_services(app.services())
        .with_langs(Lang::Es)
}

#[test]
fn each_application_its_own_translations() {
    let application = |name: &str, text| {
        zeste::Application::new(name, "1")
            .languages::<Lang>()
            .translations(spanish(text))
    };
    let (first, second) = (
        application("One", "No encontrado."),
        application("Two", "No hallado."),
    );
    assert_eq!(Msg::NotFound.text(ctx(&first)), "No encontrado.");
    assert_eq!(Msg::NotFound.text(ctx(&second)), "No hallado.");
    // A bare enum: the process's default, the first application's.
    assert_eq!(Msg::NotFound.text(Lang::Es), "No encontrado.");
}
