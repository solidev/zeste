//! `zeste messages` on a crate written in a folder of the target
//! directory: its catalogues created, a text added, a text removed, a
//! translation kept, idempotent.

use std::path::PathBuf;

use super::workspace::Package;
use super::{read, write_package};

/// A crate in `target/tmp/translate-<name>`, its `src/lib.rs` `code`.
fn crate_with(name: &str, code: &str) -> Package {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp")
        .join(format!("translate-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/lib.rs"), code).unwrap();
    let sources = vec![dir.join("src"), dir.join("tests")];
    Package {
        name: name.to_owned(),
        dir,
        master: "en".to_owned(),
        sources,
        library: false,
    }
}

fn codes() -> Vec<String> {
    vec!["en".to_owned(), "fr".to_owned(), "pl".to_owned()]
}

#[test]
fn catalogues_follow_the_code() {
    let package = crate_with(
        "follow",
        "fn f() { tr!(l, \"Title\"); tr!(l, \"{n} book\", \"{n} books\", n = 1); }",
    );
    let lines = write_package(&package, &codes(), false).unwrap();
    assert_eq!(
        lines,
        [
            "follow: locale/fr.po: created",
            "follow: locale/pl.po: created"
        ]
    );
    assert!(!package.file("en").exists(), "no ids: no master's file");
    let pl = read(&package.file("pl")).unwrap().unwrap();
    assert_eq!(
        pl.find(None, "{n} book").unwrap().strs.len(),
        3,
        "Polish has three forms"
    );
    assert!(pl.header("Plural-Forms").unwrap().starts_with("nplurals=3"));

    let fr_path = package.file("fr");
    let fr = std::fs::read_to_string(&fr_path).unwrap();
    std::fs::write(
        &fr_path,
        fr.replace(
            "msgid \"Title\"\nmsgstr \"\"",
            "msgid \"Title\"\nmsgstr \"Titre\"",
        ),
    )
    .unwrap();
    std::fs::write(
        package.dir.join("src/lib.rs"),
        "fn f() { tr!(l, \"Title\"); tr!(l, id = \"home.intro\"); }",
    )
    .unwrap();
    let lines = write_package(&package, &codes(), false).unwrap();
    assert_eq!(
        lines,
        [
            "follow: locale/fr.po: 1 new, 1 gone",
            "follow: locale/pl.po: 1 new, 1 gone",
            "follow: locale/en.po: created"
        ]
    );
    let fr = read(&fr_path).unwrap().unwrap();
    assert_eq!(
        fr.find(None, "Title").unwrap().strs,
        ["Titre"],
        "a translation kept"
    );
    assert!(fr.entries.iter().any(|e| e.obsolete && e.id == "{n} book"));
    let en = read(&package.file("en")).unwrap().unwrap();
    let intro = en.find(None, "home.intro").unwrap();
    assert_eq!(intro.extracted, ["An id: write the master's text here."]);
    assert!(
        en.find(None, "Title").is_none(),
        "a text is not in the master's file"
    );
    assert_eq!(intro.references, ["src/lib.rs:1"]);

    assert!(
        write_package(&package, &codes(), false).unwrap().is_empty(),
        "idempotent"
    );
}

#[test]
fn check_lists_what_is_not_translated() {
    let package = crate_with(
        "check",
        "fn f() { tr!(l, \"Title\"); tr!(l, \"Subtitle\"); tr!(l, id = \"home.intro\"); tr!(l, \"Title\"); }",
    );
    assert!(super::check::package_warnings(&package, &codes()).len() == 2);
    write_package(&package, &codes(), false).unwrap();
    let fr_path = package.file("fr");
    let fr = std::fs::read_to_string(&fr_path).unwrap();
    let fr = fr.replace(
        "msgid \"Title\"\nmsgstr \"\"",
        "msgid \"Title\"\nmsgstr \"Titre\"",
    );
    let fr = fr.replace(
        "msgid \"Subtitle\"\nmsgstr \"\"",
        "#, fuzzy\nmsgid \"Subtitle\"\nmsgstr \"Sous-titre\"",
    );
    std::fs::write(&fr_path, fr).unwrap();
    let warnings = super::check::package_warnings(&package, &codes());
    assert_eq!(
        warnings,
        [
            "translations: check: 2 texts not translated into `fr` (locale/fr.po), its master's \
             shown: \"Subtitle\", \"home.intro\"; `zeste messages`, then a translator",
            "translations: check: 3 texts not translated into `pl` (locale/pl.po), its master's \
             shown: \"Title\", \"Subtitle\", \"home.intro\"; `zeste messages`, then a translator",
        ]
    );
}

#[test]
fn an_id_written_in_the_master_s_file_loses_its_note() {
    let package = crate_with("note", "fn f() { tr!(l, id = \"home.intro\"); }");
    write_package(&package, &codes(), false).unwrap();
    let en_path = package.file("en");
    let en = std::fs::read_to_string(&en_path).unwrap();
    let en = en.replace(
        "msgid \"home.intro\"\nmsgstr \"\"",
        "msgid \"home.intro\"\nmsgstr \"Welcome\"",
    );
    std::fs::write(&en_path, en).unwrap();
    assert_eq!(
        write_package(&package, &codes(), false).unwrap(),
        ["note: locale/en.po: 0 new, 0 gone"]
    );
    let intro = read(&en_path)
        .unwrap()
        .unwrap()
        .find(None, "home.intro")
        .unwrap()
        .clone();
    assert!(intro.extracted.is_empty());
    let fr = read(&package.file("fr")).unwrap().unwrap();
    assert_eq!(
        fr.find(None, "home.intro").unwrap().extracted,
        ["An id: the master's text is in locale/en.po."]
    );
}

#[test]
fn a_test_s_texts_are_the_crate_s() {
    let package = crate_with("targets", "fn f() { tr!(l, \"Title\"); }");
    std::fs::create_dir_all(package.dir.join("tests")).unwrap();
    std::fs::write(
        package.dir.join("tests/page.rs"),
        "fn t() { tr!(l, id = \"home.late\", n = 2); }",
    )
    .unwrap();
    write_package(&package, &codes(), false).unwrap();
    let pl = read(&package.file("pl")).unwrap().unwrap();
    let late = pl.find(None, "home.late").unwrap();
    assert_eq!(late.references, ["tests/page.rs:1"]);
    assert_eq!(late.plural.as_deref(), Some("home.late"));
    assert_eq!(late.strs.len(), 3, "a counted id has the language's forms");
    let en = read(&package.file("en")).unwrap().unwrap();
    assert_eq!(
        en.find(None, "home.late").unwrap().strs.len(),
        2,
        "the master's file too"
    );
}

#[test]
fn check_says_what_is_not_the_code_s() {
    let mut package = crate_with("checked", "fn f() { tr!(l, \"Title\"); }");
    package.library = true;
    let lines = write_package(&package, &codes(), true).unwrap();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("locale/fr.po: not the code's texts")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("locale/checked.pot: not the code's texts")),
        "{lines:?}"
    );
    assert!(!package.file("fr").exists(), "--check writes nothing");
    write_package(&package, &codes(), false).unwrap();
    assert!(write_package(&package, &codes(), true).unwrap().is_empty());
}

/// An application's languages, for the libraries' lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

#[test]
fn an_application_starts_a_library_s_translation() {
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/translate-library-app");
    let _ = std::fs::remove_dir_all(&dir);
    let catalogue = &zeste_api_catalogue();
    let line = super::library::write(&dir, catalogue, "es").unwrap();
    assert_eq!(line.as_deref(), Some("locale/zeste-api/es.po: created"));
    let es = read(&dir.join("locale/zeste-api/es.po")).unwrap().unwrap();
    assert_eq!(es.find(None, "Not found.").unwrap().strs, [""]);
    let throttled = es
        .find(
            None,
            "Request was throttled. Expected available in {n} second.",
        )
        .unwrap();
    assert_eq!(throttled.strs.len(), 2, "Spanish's two forms");
    assert!(es.header("Plural-Forms").unwrap().starts_with("nplurals=2"));
    assert_eq!(
        super::library::write(&dir, catalogue, "es").unwrap(),
        None,
        "idempotent"
    );
}

/// zeste's messages' list.
fn zeste_api_catalogue() -> &'static zeste::query::translate::library::Catalogue {
    &zeste::api::messages::CATALOGUE
}

#[test]
fn check_holds_an_application_s_translations_to_its_libraries() {
    use zeste::query::translate::library::{Entry, Libraries, Part, Text};
    static LIBRARIES: Libraries = Libraries::new(&[
        Entry {
            library: "zeste-api",
            code: "es",
            context: None,
            id: "Not found.",
            plural: None,
            key: 1,
            text: Text::Single(&[Part::Lit("No encontrado.")]),
        },
        Entry {
            library: "zeste-api",
            code: "es",
            context: None,
            id: "Gone away.",
            plural: None,
            key: 2,
            text: Text::Single(&[Part::Lit("Se fue.")]),
        },
        Entry {
            library: "zeste-api",
            code: "es",
            context: None,
            id: "Not a valid string.",
            plural: Some("Not valid strings."),
            key: 3,
            text: Text::Single(&[]),
        },
    ]);
    let app = zeste::Application::new("Shelves", "1").languages::<Lang>();
    let lines = super::libraries_check::warnings(&app);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("translations: zeste-api has no `es`")),
        "{lines:?}"
    );
    let app = app.translations(&LIBRARIES);
    let lines = super::libraries_check::warnings(&app);
    assert!(
        !lines.iter().any(|l| l.contains("has no `es`")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("`Gone away.` is not a text of zeste-api")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("`Not a valid string.` is not a plural in zeste-api")),
        "{lines:?}"
    );
    let left = zeste_api_catalogue().texts.len() - 2;
    let untranslated =
        format!("locale/zeste-api/es.po: {left} of zeste-api's texts not translated");
    assert!(lines.iter().any(|l| l.contains(&untranslated)), "{lines:?}");
}
