//! What `zeste add pages` writes of a model's fields: typed inputs, a
//! `<select>` per key whose target was found.

use super::{KeyTarget, PageSet};
use zeste_cli::RuleArg;

fn fields() -> Vec<(String, String)> {
    [
        ("id", "BookId"),
        ("title", "String"),
        ("year", "i32"),
        ("published", "Option<Date>"),
        ("author_id", "AuthorId"),
        ("editor_id", "Option<EditorId>"),
        ("shelf_id", "ShelfId"),
        ("available", "bool"),
    ]
    .iter()
    .map(|(n, t)| ((*n).to_owned(), (*t).to_owned()))
    .collect()
}

fn targets() -> Vec<KeyTarget> {
    vec![
        KeyTarget {
            model: "Author".into(),
            path: "catalog_models::Author".into(),
            label: Some("name".into()),
        },
        KeyTarget {
            model: "Editor".into(),
            path: "press_models::Editor".into(),
            label: None,
        },
    ]
}

#[test]
fn a_forms_inputs_follow_the_fields_types() {
    let (fields, keys) = (fields(), targets());
    let set = PageSet {
        model: "Book",
        models: "catalog_models",
        module: "books",
        path: "books",
        fields: &fields,
        excluded: &[],
        keys: &keys,
        rule: RuleArg::Anyone,
        bare: true,
    };
    let form = &set.templates()[2].1;
    for line in [
        r#"{% call f::text(form, "title", "title") %}"#,
        r#"{% call f::typed(form, "year", "year", "number", "1") %}"#,
        r#"{% call f::typed(form, "published", "published", "date", "") %}"#,
        r#"{% call f::select(form, "author", "author", author_options, false) %}"#,
        r#"{% call f::select(form, "editor", "editor", editor_options, true) %}"#,
        // A key whose target was not found: its number, as text.
        r#"{% call f::text(form, "shelf", "shelf") %}"#,
        r#"{% call f::checkbox(form, "available", "available") %}"#,
    ] {
        assert!(form.contains(line), "{line}\n{form}");
    }
    let module = set.module();
    for part in [
        "use catalog_models::Author;\nuse press_models::Editor;\nuse zeste::query::Query;\n",
        "pub author_options: Vec<(String, String)>,",
        "page.ctx.db.all(&Query::<Author>::new()).await?",
        ".map(|row| (zeste::pages::set::key_text(&row), row.name.to_string()))",
        ".map(|row| (zeste::pages::set::key_text(&row), zeste::pages::set::key_text(&row)))",
        "Ok(BookEdit { form, author_options, editor_options })",
        "_: Option<Book>, page: &PageCall)",
        "#[zeste::template(\"form.html\")]\npub struct BookEdit {",
    ] {
        assert!(module.contains(part), "{part}\n{module}");
    }
}
