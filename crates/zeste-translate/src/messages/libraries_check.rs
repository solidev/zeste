//! What `zeste check` says of the application's libraries' translations:
//! per library, the application's languages it does not translate (its
//! master's text shown), and for each of the application's files for it
//! (`locale/<library>/<code>.po`), the texts the library no longer has
//! (removed or reworded by an update: not shown), a plural for a text
//! that is not one (or the reverse), and the texts left untranslated.

use zeste::query::translate::library::{Catalogue, Entry, Libraries};

/// The lines of `app`.
pub fn warnings(app: &zeste::Application) -> Vec<String> {
    let known = app.translations_known();
    let codes: Vec<&str> = app
        .services()
        .get::<zeste::api::langs::RequestLanguages>()
        .map(|l| l.codes.to_vec())
        .unwrap_or_default();
    let entries: &[Entry] = known.libraries.map_or(&[], |l: &Libraries| l.entries);
    let mut out = Vec::new();
    for catalogue in &known.catalogues {
        let own: Vec<&Entry> = entries
            .iter()
            .filter(|e| e.library == catalogue.name)
            .collect();
        out.extend(missing_languages(catalogue, &codes, &own));
        out.extend(own.iter().filter_map(|entry| unknown(catalogue, entry)));
        out.extend(untranslated(catalogue, &own));
    }
    out
}

/// The application's languages the library translates nowhere.
fn missing_languages(catalogue: &Catalogue, codes: &[&str], own: &[&Entry]) -> Vec<String> {
    codes
        .iter()
        .filter(|code| **code != catalogue.master && !catalogue.languages.contains(code))
        .filter(|code| !own.iter().any(|e| e.code == **code))
        .map(|code| {
            format!(
                "translations: {} has no `{code}`: its master's ({}) is shown; `zeste messages \
                 --library {} --lang {code}` starts the application's",
                catalogue.name, catalogue.master, catalogue.name
            )
        })
        .collect()
}

/// An application's translation of a text the library does not have, or
/// of another shape.
fn unknown(catalogue: &Catalogue, entry: &Entry) -> Option<String> {
    let file = format!("locale/{}/{}.po", entry.library, entry.code);
    let listed = catalogue
        .texts
        .iter()
        .find(|t| t.context == entry.context && t.id == entry.id);
    match listed {
        None => Some(format!(
            "translations: {file}: `{}` is not a text of {} (removed or reworded by an \
             update): not shown; `zeste messages --library {} --lang {}` marks it",
            entry.id, catalogue.name, catalogue.name, entry.code
        )),
        Some(text) if text.plural.is_some() != entry.plural.is_some() => Some(format!(
            "translations: {file}: `{}` is {} in {}: not shown",
            entry.id,
            if text.plural.is_some() {
                "a plural"
            } else {
                "not a plural"
            },
            catalogue.name
        )),
        Some(_) => None,
    }
}

/// Per language the application translates the library in, the texts it
/// leaves to the library's master (the library not translating them
/// either).
fn untranslated(catalogue: &Catalogue, own: &[&Entry]) -> Vec<String> {
    let mut codes: Vec<&str> = own.iter().map(|e| e.code).collect();
    codes.sort_unstable();
    codes.dedup();
    codes
        .into_iter()
        .filter(|code| !catalogue.languages.contains(code))
        .filter_map(|code| {
            let given = |t: &&zeste::query::translate::library::Listed| {
                own.iter()
                    .any(|e| e.code == code && e.context == t.context && e.id == t.id)
            };
            let left = catalogue.texts.iter().filter(|t| !given(t)).count();
            (left > 0).then(|| {
                format!(
                    "translations: locale/{}/{code}.po: {left} of {}'s texts not translated: its \
                     master's shown",
                    catalogue.name, catalogue.name
                )
            })
        })
        .collect()
}
