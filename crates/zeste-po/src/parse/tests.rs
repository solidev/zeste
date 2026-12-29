use crate::{Catalogue, ParseError};

const FILE: &str = r#"# French translations.
msgid ""
msgstr ""
"Language: fr\n"
"Plural-Forms: nplurals=2; plural=(n > 1);\n"

# The translator's note.
#. The page's title.
#: src/lib.rs:12 src/pages.rs:3
#, rust-format
msgid "Ingredients"
msgstr "Ingrédients"

msgctxt "month"
msgid "May"
msgstr "Mai"

msgid "{n} bread left"
msgid_plural "{n} breads left"
msgstr[0] "{n} pain restant"
msgstr[1] "{n} pains restants"

#, fuzzy
msgid "Hello {name}"
msgstr "Salut {name}"

msgid "home.intro"
msgstr ""
"A first line,\n"
"and a \"quoted\" second."
msgid "Untranslated"
msgstr ""

#~ msgid "Gone"
#~ msgstr "Parti"
"#;

#[test]
fn every_kind_of_entry() {
    let catalogue = Catalogue::parse(FILE).unwrap();
    assert_eq!(catalogue.entries.len(), 8);
    let title = catalogue.find(None, "Ingredients").unwrap();
    assert_eq!(title.strs, ["Ingrédients"]);
    assert_eq!(title.comments, ["The translator's note."]);
    assert_eq!(title.extracted, ["The page's title."]);
    assert_eq!(title.references, ["src/lib.rs:12", "src/pages.rs:3"]);
    assert_eq!(title.flags, ["rust-format"]);
    assert_eq!(title.line, 7);
    assert!(title.is_translated());
    assert_eq!(catalogue.find(Some("month"), "May").unwrap().strs, ["Mai"]);
    assert!(catalogue.find(None, "May").is_none());
    let bread = catalogue.find(None, "{n} bread left").unwrap();
    assert_eq!(bread.plural.as_deref(), Some("{n} breads left"));
    assert_eq!(bread.strs.len(), 2);
    let hello = catalogue.find(None, "Hello {name}").unwrap();
    assert!(hello.fuzzy && !hello.is_translated());
    let intro = catalogue.find(None, "home.intro").unwrap();
    assert_eq!(intro.strs, ["A first line,\nand a \"quoted\" second."]);
    assert!(
        !catalogue
            .find(None, "Untranslated")
            .unwrap()
            .is_translated()
    );
    assert!(catalogue.find(None, "Gone").is_none());
    assert!(catalogue.entries.last().unwrap().obsolete);
}

#[test]
fn the_header() {
    let catalogue = Catalogue::parse(FILE).unwrap();
    assert_eq!(catalogue.header("language").as_deref(), Some("fr"));
    let forms = catalogue.plural_forms().unwrap().unwrap();
    assert_eq!((forms.count, forms.index(0), forms.index(2)), (2, 0, 1));
    assert!(Catalogue::parse("").unwrap().plural_forms().is_none());
}

#[test]
fn written_and_read_again() {
    let catalogue = Catalogue::parse(FILE).unwrap();
    let written = catalogue.write();
    let again = Catalogue::parse(&written).unwrap();
    let lines = |c: &Catalogue| c.entries.iter().map(|e| e.line).collect::<Vec<_>>();
    let mut without_lines = again.clone();
    for (entry, line) in without_lines.entries.iter_mut().zip(lines(&catalogue)) {
        entry.line = line;
    }
    assert_eq!(without_lines, catalogue);
    assert!(written.contains("msgid \"home.intro\"\nmsgstr \"\"\n\"A first line,\\n\"\n"));
    assert!(written.contains("#~ msgid \"Gone\"\n#~ msgstr \"Parti\"\n"));
    assert_eq!(Catalogue::parse(&written).unwrap().write(), written);
}

/// The error of a file.
fn error(text: &str) -> ParseError {
    Catalogue::parse(text).unwrap_err()
}

#[test]
fn mistakes_and_their_lines() {
    let said = |text: &str| error(text).to_string();
    assert_eq!(
        said("msgid \"a\"\nmsgstr \"b\"\nmsgid \"a\"\nmsgstr \"c\"\n"),
        "line 3: a second entry for `a`"
    );
    assert_eq!(
        said("msgid \"a\"\n\nmsgstr \"b\"\n"),
        "line 1: `msgid \"a\"` has no `msgstr`"
    );
    assert_eq!(
        said("msgid \"a\"\nmsgstr \"b\n"),
        "line 2: `\"b` is not a quoted string"
    );
    assert_eq!(
        said("msgid \"a\"\nmsgtxt \"b\"\n"),
        "line 2: `msgtxt` is not expected here"
    );
    assert_eq!(
        said("\"a\"\n"),
        "line 1: a string that continues nothing: a keyword was expected"
    );
    assert_eq!(
        said("#. a\n"),
        "line 1: comments without an entry: `msgid` was expected"
    );
    assert_eq!(
        said("msgid \"a\"\nmsgid_plural \"as\"\nmsgstr \"b\"\n"),
        "line 3: a plural's translations are `msgstr[0]`, `msgstr[1]`…"
    );
    assert_eq!(
        said("msgid \"a\"\nmsgid_plural \"as\"\nmsgstr[1] \"b\"\n"),
        "line 3: `msgstr[1]`: `msgstr[0]` was expected"
    );
    assert_eq!(
        said("msgid \"a\"\nmsgstr[0] \"b\"\n"),
        "line 2: `msgstr[0]` without `msgid_plural`"
    );
    assert_eq!(
        said("msgid \"\\q\"\n"),
        "line 1: `\\q` is not an escape of a `.po` string"
    );
    assert_eq!(
        said("msgid\n"),
        "line 1: `msgid`: a keyword and a quoted string were expected"
    );
}

#[test]
fn an_obsolete_entry_may_repeat_a_live_one() {
    let text = "msgid \"a\"\nmsgstr \"b\"\n\n#~ msgid \"a\"\n#~ msgstr \"c\"\n";
    let catalogue = Catalogue::parse(text).unwrap();
    assert_eq!(catalogue.find(None, "a").unwrap().strs, ["b"]);
}
