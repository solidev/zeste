//! An application translating its libraries (Django's `LOCALE_PATHS`):
//! this crate's `locale/zeste-api/` gives zeste's messages in Spanish (zeste
//! has English and French) and replaces one of its French sentences;
//! `locale/zeste-translate-library/es.po` gives the tests' library a
//! language it does not have. Read when the crate compiles
//! (`libraries!()`), installed with the application.

use zeste::api::Msg;
use zeste::query::translate::{HasLanguage, Translate};
use zeste_translate_library::{Notice, aligned, greeting, shelf};

/// A language by its code.
struct Code(&'static str);

impl HasLanguage for Code {
    fn language_index(&self) -> usize {
        usize::MAX
    }

    fn language_code(&self) -> &'static str {
        self.0
    }
}

#[test]
fn an_application_translates_its_libraries() {
    let libraries = zeste::translate::libraries!();
    assert_eq!(libraries.entries.len(), 7);
    let _app = zeste::Application::new("Shelves", "1").translations(libraries);

    // A language zeste does not have, added.
    assert_eq!(Msg::NotFound.text(Code("es")), "No encontrado.");
    assert_eq!(
        Msg::MaxLength { max: 10 }.text(Code("es")),
        "Asegúrese de que este campo no tenga más de 10 caracteres."
    );
    assert_eq!(
        Msg::Throttled { n: 1 }.text(Code("es")),
        "Solicitud fue regulada. Disponible en 1 segundo."
    );
    assert_eq!(
        Msg::Throttled { n: 3 }.text(Code("es")),
        "Solicitud fue regulada. Disponible en 3 segundos."
    );
    assert_eq!(
        Msg::Forbidden.text(Code("es")),
        "You do not have permission to perform this action.",
        "not given: zeste's English"
    );
    // One of zeste's sentences replaced; the others zeste's own French.
    assert_eq!(Msg::Required.text(Code("fr")), "Obligatoire.");
    assert_eq!(Msg::NotFound.text(Code("fr")), "Pas trouvé.");
    assert_eq!(Msg::Required.text(Code("en")), "This field is required.");
    // The tests' library in Spanish.
    assert_eq!(greeting(Code("es"), "Ada"), "Hola Ada");
    assert_eq!(
        shelf(Code("es")),
        "Shelf",
        "not given: the library's English"
    );
    assert_eq!(Notice::Left { n: 1 }.text(Code("es")), "Queda 1 libro");
    assert_eq!(Notice::Left { n: 2 }.text(Code("es")), "Quedan 2 libros");
    assert_eq!(greeting(Code("fr"), "Ada"), "Bonjour Ada", "its own French");
    // A value's format kept: the library formats it, the translation
    // places it.
    assert_eq!(aligned(Code("es"), 5), "  5 en el estante");
    assert_eq!(aligned(Code("en"), 42), " 42 on the shelf");

    let known = _app.translations_known();
    let names: Vec<&str> = known.catalogues.iter().map(|c| c.name).collect();
    assert_eq!(names, ["zeste-api"]);
    assert_eq!(zeste::api::messages::CATALOGUE.languages, ["fr"]);
}
