//! [`HasLanguage`]: what says the language a text is shown in, for
//! zeste's translations (`tr!(lang, "…")`, `#[derive(Translate)]`).

/// What says a language: the application's languages' enum
/// (`#[derive(Languages)]` implements it), a page's call, a request's
/// context (its first language), a template's struct that holds one
/// (`#[derive(HasLanguage)]`). `tr!(x, "…")` takes any of them, or a
/// reference to one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not say a language: `tr!` takes the languages' enum, a page's call, \
               a `Ctx`, or a struct that derives `HasLanguage`",
    label = "not a language"
)]
pub trait HasLanguage {
    /// The language's place in `[workspace.metadata.zeste] languages`:
    /// `0` for the master.
    fn language_index(&self) -> usize;

    /// The language's code (`fr`): what a library's catalogue (a crate
    /// with `source_language`, built in another workspace) is matched
    /// on. `""` when nothing says one (a request of an application
    /// without languages): the library's master.
    fn language_code(&self) -> &'static str;

    /// The application's translations of its libraries
    /// (`Application::translations`), when this says which application
    /// it is in (a request's context, a page's call): a library's text is
    /// read from them first. `None` for a bare languages' enum: the
    /// process's default, the first application's.
    fn translations(&self) -> Option<&'static super::library::Libraries> {
        None
    }
}

impl<T: HasLanguage + ?Sized> HasLanguage for &T {
    fn language_index(&self) -> usize {
        (**self).language_index()
    }

    fn language_code(&self) -> &'static str {
        (**self).language_code()
    }

    fn translations(&self) -> Option<&'static super::library::Libraries> {
        (**self).translations()
    }
}
