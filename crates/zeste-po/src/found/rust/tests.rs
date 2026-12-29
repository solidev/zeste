use super::*;

const RUST: &str = r##"
fn page(lang: Lang) -> String {
    // A note for the code.
    // Translators: the title of the page,
    // shown in the browser's tab.
    let title = tr!(lang, "Ingredients");
    let line = format!("{}", tr!(lang, ctx = "month", "May"));
    vec![tr!(lang, "{n} bread", "{n} breads", n = 2), tr!(lang, id = "home.intro")];
    tr!(lang, r#"A "quoted" text"#, x = 1)
}

#[derive(Translate)]
enum LoanError {
    /// The book is lent to someone else.
    #[msg("This book is out.")]
    Out,
    #[msg("{n} day late", plural = "{n} days late", count = n)]
    Late { n: u32 },
    #[msg(id = "loan.long", ctx = "mail")]
    Long,
}
"##;

#[test]
fn the_messages_of_rust_code() {
    let found = rust(RUST, "src/lib.rs");
    let ids: Vec<&str> = found.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "Ingredients",
            "May",
            "{n} bread",
            "home.intro",
            "A \"quoted\" text",
            "This book is out.",
            "{n} day late",
            "loan.long"
        ]
    );
    assert_eq!(found[0].place, "src/lib.rs:6");
    assert_eq!(
        found[0].comments,
        ["the title of the page,", "shown in the browser's tab."]
    );
    assert_eq!(found[1].context.as_deref(), Some("month"));
    assert!(found[1].comments.is_empty());
    assert_eq!(found[2].plural.as_deref(), Some("{n} breads"));
    assert!(found[3].is_id && !found[2].is_id);
    assert_eq!(found[5].comments, ["The book is lent to someone else."]);
    assert_eq!(found[6].plural.as_deref(), Some("{n} days late"));
    assert!(found[7].is_id);
    assert_eq!(found[7].context.as_deref(), Some("mail"));
    assert_eq!(found[7].place, "src/lib.rs:19");
}

#[test]
fn the_messages_of_a_template() {
    let text = "<h1>{{ tr!(self.lang, \"Ingredients\") }}</h1>\n\
        {# Translators: a loop's line #}\n\
        {% for b in breads %}<p>{{ tr!(self.lang, \"{n} left (\\\"x\\\")\", \"{n} left\", n = b.left) }}</p>{% endfor %}\n\
        <section>{{ tr!(self, id = \"home.intro\")|safe }}</section> {{ str!(x) }}";
    let found = crate::found::templates::template(text, "templates/home.html");
    let ids: Vec<&str> = found.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["Ingredients", "{n} left (\"x\")", "home.intro"]);
    assert_eq!(found[1].place, "templates/home.html:3");
    assert_eq!(found[1].comments, ["a loop's line"]);
    assert_eq!(found[2].place, "templates/home.html:4");
}

#[test]
fn a_counted_id_has_the_plural_s_shape() {
    let code = "fn f() { tr!(l, id = \"loans.late\", n = late); tr!(l, id = \"home.intro\", name = x); }\n\
        #[derive(Translate)] enum E { #[msg(id = \"loans.many\", count = k)] Many { k: u32 } }";
    let found = rust(code, "src/lib.rs");
    assert_eq!(found[0].plural.as_deref(), Some("loans.late"));
    assert_eq!(found[1].plural, None);
    assert_eq!(found[2].plural.as_deref(), Some("loans.many"));
}

#[test]
fn a_choice_s_label() {
    let code = "#[derive(TextChoices)] enum S {\n\
        /// Open to borrowers.\n\
        #[choice(\"open\", \"Open\")] Open,\n\
        #[choice(\"x\", \"Cancelled\", ctx = \"booking\")] Cancelled,\n\
        #[choice(\"in_progress\")] InProgress,\n\
        #[choice(other)] Other(String) }";
    let found = rust(code, "src/lib.rs");
    let ids: Vec<&str> = found.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["Open", "Cancelled", "In progress"]);
    assert_eq!(found[0].comments, ["Open to borrowers."]);
    assert_eq!(found[1].context.as_deref(), Some("booking"));
    assert_eq!(found[2].place, "src/lib.rs:5");
}
