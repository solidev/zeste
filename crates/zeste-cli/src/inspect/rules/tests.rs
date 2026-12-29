use super::*;

const FILE: &str = r#"[
        ["shop_item", "order_id", "shop_order", "id", "CASCADE"],
        ["shop_item", "owner_id", "auth_user", "id", "SET_NULL"],
        ["shop_item", "kind_id", "shop_kind", "id", "PROTECT"],
        ["shop_item", "plain_id", "shop_kind", "id", "DO_NOTHING"],
        ["shop_item", "odd_id", "shop_kind", "id", "SET_DEFAULT"]
    ]"#;

/// The book gives the script to copy: the same code as the tool's.
#[test]
fn the_books_script_is_the_tools() {
    let tool = include_str!("../../../../../tools/django/on_delete_rules.py");
    let book = include_str!("../../../../../book/src/django.md");
    let code: Vec<&str> = tool
        .lines()
        .skip_while(|l| !l.starts_with("import "))
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect();
    let at = book
        .find("import collections")
        .expect("the script in the book");
    let shown: Vec<&str> = book[at..].lines().take_while(|l| *l != "```").collect();
    assert_eq!(shown, code);
}

#[test]
fn django_rules_as_zestes() {
    let rules = Rules::parse(FILE).unwrap();
    let rule = |c: &str| rules.get("shop_item", c).unwrap().on_delete;
    assert_eq!(rule("order_id"), Some("cascade"));
    assert_eq!(rule("owner_id"), Some("set_null"));
    assert_eq!(rule("kind_id"), Some("restrict"));
    assert_eq!(rule("plain_id"), None);
    // No equivalent: as the database says.
    assert_eq!(rule("odd_id"), None);
    // The database's own rule wins.
    assert_eq!(
        rules.in_code("shop_item", "order_id", None),
        Some("cascade")
    );
    assert_eq!(
        rules.in_code("shop_item", "order_id", Some("set_null")),
        None
    );
    assert!(Rules::parse(r#"[["a", "b"]]"#).is_err());
}

#[test]
fn keys_of_a_kept_model_rewritten() {
    let rules = Rules::parse(FILE).unwrap();
    let source = "\
#[model(table = \"shop_item\")]
pub struct Item {
    pub id: i64,
    #[fk(table = \"shop_order\", unfollowed, constraint = \"c1\", index = \"i1\", deferred)]
    pub order_id: i64,
    /// Who.
    #[fk(table = \"auth_user\", on_delete = cascade, in_code, unfollowed, constraint = \"c2\")]
    pub owner_id: Option<i64>,
    #[fk(table = \"shop_kind\", external, constraint = \"c3\")]
    pub kind_id: i64,
    #[column(max_length = 4, default = Status::Active)]
    pub status: Status,
    #[fk(table = \"shop_kind\", on_delete = set_null, in_code, unfollowed)]
    pub plain_id: Option<i64>,
    #[fk(table = \"other\", unfollowed)]
    pub other_id: i64,
    #[fk(
        table = \"shop_order\",
        unfollowed,
        constraint = \"c9\",
        deferred
    )]
    pub order_id: i64,
}
";
    // Already right, in another order: left alone.
    let right = "#[model(table = \"shop_item\")]\npub struct Item {\n    \
                     #[fk(table = \"shop_order\", on_delete = cascade, in_code, unfollowed)]\n    \
                     pub order_id: i64,\n}\n";
    assert_eq!(
        rewrite_keys(right, "shop_item", &rules),
        (right.to_owned(), 0)
    );
    let (out, changed) = rewrite_keys(source, "shop_item", &rules);
    assert_eq!(changed, 5, "{out}");
    // The rest of a model kept is left as written: a Rust `default` the
    // developer moved into it stays.
    assert!(
        out.contains(
            "    #[column(max_length = 4, default = Status::Active)]\n    pub status: Status,"
        ),
        "{out}"
    );
    // Written on one line, rustfmt's lines gone.
    assert!(out.contains("    #[fk(table = \"shop_order\", unfollowed, on_delete = cascade, in_code, constraint = \"c9\", deferred)]\n    pub order_id"), "{out}");
    assert!(out.contains("#[fk(table = \"shop_order\", unfollowed, on_delete = cascade, in_code, constraint = \"c1\", index = \"i1\", deferred)]"), "{out}");
    assert!(out.contains("#[fk(table = \"auth_user\", unfollowed, on_delete = set_null, in_code, constraint = \"c2\")]"), "{out}");
    // External too (its target may be a foreign table); no rule:
    // written without one.
    assert!(
            out.contains(
                "#[fk(table = \"shop_kind\", external, on_delete = restrict, in_code, constraint = \"c3\")]"
            ),
            "{out}"
        );
    assert!(
        out.contains("    #[fk(table = \"shop_kind\", unfollowed)]\n    pub plain_id"),
        "{out}"
    );
    assert!(
        out.contains("#[fk(table = \"other\", unfollowed)]"),
        "{out}"
    );
    assert_eq!(rewrite_keys(&out, "shop_item", &rules).1, 0);
}
