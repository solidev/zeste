//! The application's translations of its libraries (book:
//! "Translations", "Translating a library"): the libraries' lists of
//! their texts ([`Application::catalogue`]; zeste's own messages always),
//! and the application's own files for them
//! ([`Application::translations`]), which the libraries' calls read first.

use zeste_query::translate::library::{self, Catalogue, Libraries};

use crate::Application;
use crate::plugin::Setup;

/// What the application knows of its libraries' translations: a service
/// of its state.
#[derive(Clone, Default)]
pub struct Translations {
    /// The libraries' lists, zeste-api's first.
    pub catalogues: Vec<&'static Catalogue>,
    /// The application's files for them.
    pub libraries: Option<&'static Libraries>,
}

impl Application {
    /// The application's translations of its libraries:
    /// `.translations(zeste::translate::libraries!())`, its
    /// `locale/<library>/<code>.po` read when it compiles. A library's
    /// text is written from them first, in a language they give, else
    /// from the library's own catalogue, else in its master.
    pub fn translations(mut self, libraries: &'static Libraries) -> Application {
        library::install(libraries);
        let mut translations = self.translations_known();
        translations.libraries = Some(libraries);
        self.plugins.services.insert(translations);
        self
    }

    /// A library's list of its texts (`zeste::translate::catalogue!()`),
    /// which `zeste check` holds the application's translations of it to
    /// and `zeste messages --library` starts them from. A plugin registers
    /// its own ([`Setup::catalogue`]); zeste's messages are always there.
    pub fn catalogue(mut self, catalogue: &'static Catalogue) -> Application {
        Setup { app: &mut self }.catalogue(catalogue);
        self
    }

    /// What the application knows of its libraries' translations.
    pub fn translations_known(&self) -> Translations {
        let mut known = self
            .plugins
            .services
            .get::<Translations>()
            .cloned()
            .unwrap_or_default();
        let zeste = &crate::messages::CATALOGUE;
        if !known.catalogues.iter().any(|c| c.name == zeste.name) {
            known.catalogues.insert(0, zeste);
        }
        known
    }
}

impl Setup<'_> {
    /// The plugin's list of its texts (`zeste::translate::catalogue!()`),
    /// so that an application's translations of it are checked.
    pub fn catalogue(&mut self, catalogue: &'static Catalogue) -> &mut Self {
        let mut known = self.app.translations_known();
        known.catalogues.retain(|c| c.name != catalogue.name);
        known.catalogues.push(catalogue);
        self.app.plugins.services.insert(known);
        self
    }
}
