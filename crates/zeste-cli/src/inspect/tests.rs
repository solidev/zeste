use zeste_db::inspect::Problem;
use zeste_db::migrations::{ColumnState, ReferenceState, State, TableState, UniqueState};

use super::check::check;
use super::model_source::model_source;
use super::names::{camel, default_domain, field, module_of, prefix};
use super::types::rust_type;
use super::*;

pub(super) fn column(name: &str, sql_type: &str) -> ColumnState {
    ColumnState {
        name: name.to_owned(),
        sql_type: sql_type.to_owned(),
        nullable: false,
        primary_key: name == "id",
        unique: None,
        default: None,
        references: None,
        manual_key: false,
        key_name: None,
        generated: None,
    }
}

fn key(name: &str, table: &str) -> ColumnState {
    ColumnState {
        references: Some(ReferenceState {
            table: table.to_owned(),
            column: "id".to_owned(),
            on_delete: None,
            name: format!("{name}_fk"),
            index: format!("{name}_idx"),
            deferred: true,
            unindexed: false,
        }),
        ..column(name, "bigint")
    }
}

pub(super) fn table(name: &str, columns: Vec<ColumnState>) -> TableState {
    TableState {
        name: name.to_owned(),
        columns,
        uniques: Vec::new(),
        indexes: Vec::new(),
        checks: Vec::new(),
    }
}

pub(super) fn database() -> Inspected {
    let mut link = table(
        "catalog_family_labels",
        vec![
            column("id", "bigint"),
            key("family_id", "catalog_family"),
            key("label_id", "catalog_label"),
        ],
    );
    link.uniques.push(UniqueState {
        name: "catalog_family_labels_uniq".to_owned(),
        columns: vec!["family_id".to_owned(), "label_id".to_owned()],
        nulls_not_distinct: false,
    });
    Inspected {
        state: State {
            extensions: vec!["postgis".to_owned()],
            objects: Vec::new(),
            enums: Vec::new(),
            tables: vec![
                table(
                    "catalog_family",
                    vec![
                        column("id", "bigint"),
                        column("name", "character varying(200)"),
                        column("type", "text"),
                    ],
                ),
                link,
                table("catalog_label", vec![column("id", "bigint")]),
                table(
                    "_shop_calendar",
                    vec![column("id", "bigint"), column("day", "date")],
                ),
                table(
                    "logs_usage",
                    vec![column("id", "bigint"), column("ips", "cidr[]")],
                ),
            ],
        },
        problems: vec![Problem {
            table: "logs_odd".to_owned(),
            what: "no primary key".to_owned(),
        }],
        left_out: vec![("spatial_ref_sys".to_owned(), "an extension's".to_owned())],
        notes: Vec::new(),
        comments: Default::default(),
    }
}

#[test]
fn prefixes_and_names() {
    assert_eq!(
        prefix("catalog_family_labels"),
        ("catalog", "family_labels")
    );
    assert_eq!(prefix("_shop_calendar"), ("_shop", "calendar"));
    assert_eq!(prefix("solo"), ("solo", "solo"));
    assert_eq!(camel("processorlogentry"), "Processorlogentry");
    assert_eq!(camel("bill_item"), "BillItem");
    assert_eq!(default_domain("_shop"), "shop");
    assert_eq!(field("type").unwrap(), "r#type");
    assert!(field("Name").is_err());
}

#[test]
fn types() {
    let none = BTreeSet::new();
    let varchar = rust_type("character varying(30)[]", &none).unwrap();
    assert_eq!(
        (varchar.ty.as_str(), varchar.max_length, varchar.sql),
        ("Vec<String>", Some(30), None)
    );
    let inet = rust_type("inet[]", &none).unwrap();
    assert_eq!(
        (inet.ty.as_str(), inet.sql.as_deref()),
        ("Vec<Inet>", Some("inet[]"))
    );
    assert_eq!(
        rust_type("numeric(14,3)", &none).unwrap().feature,
        Some("decimal")
    );
    assert!(rust_type("numeric(40,2)", &none).is_none());
    assert!(rust_type("numeric", &none).is_none());
    assert_eq!(
        rust_type("geography(Point,4326)", &none).unwrap().ty,
        "Point"
    );
    assert_eq!(
        rust_type("geography(MultiPolygon,4326)", &none).unwrap().ty,
        "Shape"
    );
    assert!(rust_type("cidr", &none).is_none());
    let kinds = BTreeSet::from(["order_status".to_owned()]);
    let status = rust_type("order_status", &kinds).unwrap();
    assert_eq!((status.ty.as_str(), status.sql), ("OrderStatus", None));
    assert_eq!(
        rust_type("order_status[]", &kinds).unwrap().ty,
        "Vec<OrderStatus>"
    );
    // Any JSON, the prelude's `Json`: the model says how to type it.
    assert_eq!(rust_type("jsonb", &none).unwrap().ty, "Json");
    assert_eq!(
        rust_type("json", &none).unwrap().sql.as_deref(),
        Some("json")
    );
    // A binary column: `Bytes`, its type says `bytea`.
    let bytes = rust_type("bytea", &none).unwrap();
    assert_eq!((bytes.ty.as_str(), bytes.sql), ("Bytes", None));
}

#[test]
fn a_plan_proposed_written_and_read_back() {
    let inspected = database();
    let plan = Plan::propose(&inspected);
    assert_eq!(plan.domains["_shop"], "shop");
    assert_eq!(
        plan.tables["catalog_family_labels"].m2m.as_deref(),
        Some("Family.labels")
    );
    assert!(plan.skip["logs_usage"].contains("cidr[]"));
    assert!(plan.skip.contains_key("spatial_ref_sys"));
    assert_eq!(plan.extensions["postgis"], ["catalog"]);
    let text = plan.to_text("a test", &BTreeSet::new(), &[]);
    assert!(text.contains("catalog_family = \"Family\"\n"), "{text}");
    assert_eq!(Plan::parse(&text).unwrap(), plan);
}

#[test]
fn an_update_keeps_the_decisions() {
    let inspected = database();
    let mut edited = Plan::propose(&inspected);
    edited.tables.get_mut("catalog_family").unwrap().model = "ProductFamily".to_owned();
    edited.tables.remove("_shop_calendar");
    edited
        .skip
        .insert("_shop_calendar".to_owned(), "not wanted".to_owned());
    edited.tables.insert(
        "catalog_gone".to_owned(),
        TablePlan {
            model: "Gone".to_owned(),
            domain: None,
            m2m: None,
        },
    );
    let mut now = inspected.clone();
    now.state
        .tables
        .push(table("catalog_new", vec![column("id", "bigint")]));
    let (merged, new, gone) = edited.update(&Plan::propose(&now));
    assert_eq!(merged.tables["catalog_family"].model, "ProductFamily");
    assert_eq!(merged.skip["_shop_calendar"], "not wanted");
    assert_eq!(new, BTreeSet::from(["catalog_new".to_owned()]));
    // Nobody decided about it: left out, the proposal in its reason.
    assert!(!merged.tables.contains_key("catalog_new"));
    assert_eq!(merged.skip["catalog_new"], "new: proposed as \"New\"");
    assert_eq!(gone, ["catalog_gone"]);
}

/// A plan trimmed by hand, as a real port's: its comments, its order, the
/// extension and the object it leaves out are kept by an update.
#[test]
fn an_update_edits_a_hand_made_plan_in_place() {
    let hand = r#"# Trimmed by hand: only catalog's families.
[domains]
catalog = "catalog"

[extensions]
postgis = ["catalog"]

[objects]

[tables]
# the families, renamed
catalog_family = "ProductFamily"
catalog_label = "Label"
catalog_family_labels = { model = "FamilyLabels", m2m = "ProductFamily.labels" }
catalog_gone = "Gone"

[skip]
spatial_ref_sys = "an extension's"
logs_usage = "cidr[]"
hstore = "an extension only others use"
"normalize_text(text)" = "an object only others use"
_shop_calendar = "not wanted"

[api]
rule = "superuser"

[api.skip]
catalog_gone = "no API"
"#;
    let mut now = database();
    now.state.extensions.push("hstore".to_owned());
    now.state.objects.push(zeste_db::migrations::ObjectState {
        kind: "FUNCTION".to_owned(),
        name: "normalize_text(text)".to_owned(),
        sql: "CREATE FUNCTION normalize_text(text) …".to_owned(),
    });
    now.state
        .tables
        .push(table("catalog_new", vec![column("id", "bigint")]));
    let fresh = Plan::propose(&now);
    let update = |text: &str| {
        let mut document: toml_edit::DocumentMut = text.parse().unwrap();
        let (plan, new, gone) = Plan::parse(text).unwrap().update(&fresh);
        plan.write_update(&mut document, &new, &gone).unwrap();
        (document.to_string(), new, gone)
    };
    let (once, new, gone) = update(hand);
    assert_eq!(new, BTreeSet::from(["catalog_new".to_owned()]));
    assert_eq!(gone, ["catalog_gone"]);
    let expected = hand
        .replace("catalog_gone = \"Gone\"\n", "")
        .replace("catalog_gone = \"no API\"\n", "")
        .replace(
            "_shop_calendar = \"not wanted\"\n",
            "_shop_calendar = \"not wanted\"\n\
             catalog_new = \"new: proposed as \\\"New\\\"\"  # new\n",
        )
        + "# gone from the database: catalog_gone\n";
    assert_eq!(once, expected);
    // The plan read back is the merge, and `--apply` takes it.
    assert!(Plan::parse(&once).unwrap().skip.contains_key("hstore"));
    // An update of an update changes nothing.
    let (twice, new, gone) = update(&once);
    assert_eq!(twice, once);
    assert!(new.is_empty() && gone.is_empty());
}

#[test]
fn what_apply_refuses() {
    let inspected = database();
    let mut plan = Plan::propose(&inspected);
    plan.tables.remove("catalog_label");
    plan.skip.remove("logs_usage");
    plan.tables.insert(
        "logs_usage".to_owned(),
        TablePlan {
            model: "Usage".to_owned(),
            domain: None,
            m2m: None,
        },
    );
    plan.tables.get_mut("_shop_calendar").unwrap().model = "Family".to_owned();
    plan.tables.get_mut("_shop_calendar").unwrap().domain = Some("catalog".to_owned());
    let errors = check(&plan, &inspected, None).join("\n");
    assert!(
        errors.contains("catalog_label is in the database and not in the plan"),
        "{errors}"
    );
    assert!(errors.contains("logs_usage cannot be modelled"), "{errors}");
    assert!(errors.contains("are both Family in catalog"), "{errors}");
    assert!(
        errors.contains("m2m needs catalog_label modelled"),
        "{errors}"
    );
}

/// Two prefixes in one domain: two tables of one name after it have a file
/// each, by their whole name.
#[test]
fn two_prefixes_in_one_domain() {
    let mut inspected = database();
    for name in ["bank_source", "newsfeed_source", "bank_note"] {
        let source = table(name, vec![column("id", "bigint")]);
        inspected.state.tables.push(source);
    }
    let mut plan = Plan::propose(&inspected);
    assert_eq!(module_of(&plan, "bank_source"), "source");
    for name in ["bank_source", "newsfeed_source", "bank_note"] {
        plan.tables.get_mut(name).unwrap().domain = Some("legacy".to_owned());
    }
    assert_eq!(module_of(&plan, "bank_source"), "bank_source");
    assert_eq!(module_of(&plan, "newsfeed_source"), "newsfeed_source");
    assert_eq!(module_of(&plan, "bank_note"), "note");
}

/// A domain's name refused is said once, whatever its tables.
#[test]
fn a_domain_refused_once() {
    let inspected = database();
    let mut plan = Plan::propose(&inspected);
    let tables = plan.tables.len();
    for entry in plan.tables.values_mut() {
        entry.domain = Some("old_shop".to_owned());
    }
    let errors = check(&plan, &inspected, None);
    let said: Vec<&String> = errors.iter().filter(|e| e.contains("lowercase")).collect();
    assert_eq!(said.len(), 1, "{errors:#?}");
    assert!(
        said[0].contains(&format!("(the domain of {tables} tables)")),
        "{said:?}"
    );
}

#[test]
fn an_extension_left_out() {
    // A port of part of a database leaves out what only the other parts
    // use: an extension named in [skip] is not asked for in [extensions].
    let inspected = database();
    let mut plan = Plan::propose(&inspected);
    plan.extensions.remove("postgis");
    let errors = check(&plan, &inspected, None).join("\n");
    assert!(
        errors.contains("postgis: in the database, not in [extensions]"),
        "{errors}"
    );
    plan.skip
        .insert("postgis".to_owned(), "only other modules use it".to_owned());
    let errors = check(&plan, &inspected, None).join("\n");
    assert!(!errors.contains("postgis"), "{errors}");
}

#[test]
fn a_model() {
    let inspected = database();
    let plan = Plan::propose(&inspected);
    let family = inspected.state.table("catalog_family").unwrap();
    let source = model_source(
        &plan,
        &inspected,
        family,
        "catalog",
        &BTreeSet::new(),
        &BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(
        source.text,
        "//! `catalog_family`.\n\nuse zeste::prelude::*;\nuse crate::Label;\n\n#[derive(Debug, Clone, Default, Model)]\n\
         #[model(table = \"catalog_family\")]\n\
         #[m2m(name = labels, model = Label, through = \"catalog_family_labels\", from = \"family_id\", to = \"label_id\")]\n\
         pub struct Family {\n    pub id: FamilyId,\n    #[column(max_length = 200)]\n    pub name: String,\n    pub r#type: String,\n}\n"
    );
    let link = inspected.state.table("catalog_family_labels").unwrap();
    let source = model_source(
        &plan,
        &inspected,
        link,
        "catalog",
        &BTreeSet::new(),
        &BTreeMap::new(),
    )
    .unwrap();
    assert!(
        source.text.contains(
            "#[fk(Family, reverse = family_labels_set, constraint = \"family_id_fk\", index = \"family_id_idx\", deferred)]\n    pub family_id: FamilyId,"
        ),
        "{}",
        source.text
    );
    assert!(
        source
            .text
            .contains("#[unique(name = \"catalog_family_labels_uniq\", on(family_id, label_id))]")
    );
}

/// A domain in another database: written, read back, kept by an update,
/// said on its models; what cannot be is refused.
#[test]
fn a_domain_of_another_database() {
    let inspected = database();
    let mut plan = Plan::propose(&inspected);
    let text = plan.to_text("a test", &BTreeSet::new(), &[]);
    assert!(text.contains("[databases]\n"), "{text}");
    plan.databases
        .insert("shop".to_owned(), "old-shop".to_owned());
    let text = plan.to_text("a test", &BTreeSet::new(), &[]);
    assert!(
        text.contains("[databases]\nshop = \"old-shop\"\n"),
        "{text}"
    );
    assert_eq!(Plan::parse(&text).unwrap(), plan);
    assert_eq!(plan.update(&Plan::propose(&inspected)).0, plan);
    assert_eq!(check(&plan, &inspected, None), Vec::<String>::new());

    let calendar = inspected.state.table("_shop_calendar").unwrap();
    let none = BTreeSet::new();
    let source = model_source(
        &plan,
        &inspected,
        calendar,
        "shop",
        &none,
        &Default::default(),
    )
    .unwrap();
    let model = "#[model(table = \"_shop_calendar\", database = \"old-shop\")]";
    assert!(source.text.contains(model), "{}", source.text);

    let mut wrong = plan.clone();
    wrong.databases = [("shop", "Old shop"), ("nowhere", "x")]
        .map(|(domain, name)| (domain.to_owned(), name.to_owned()))
        .into();
    assert_eq!(
        check(&wrong, &inspected, None),
        [
            "[databases] nowhere: not a domain of the plan's tables",
            "[databases] shop: `Old shop` is not a database's name (lower-case letters, \
             digits, `_`, `-`)",
        ]
    );
    // A key from a database to another.
    let mut linked = inspected.clone();
    let day = table(
        "_shop_day",
        vec![column("id", "bigint"), key("family_id", "catalog_family")],
    );
    linked.state.tables.push(day);
    let mut plan = Plan::propose(&linked);
    plan.databases.insert("shop".to_owned(), "old".to_owned());
    assert_eq!(
        check(&plan, &linked, None),
        [
            "_shop_day.family_id points to catalog_family, in the database default, and its own \
             is old: a key does not go from a database to another"
        ]
    );
}

/// The same table name in two databases is two tables.
#[test]
fn the_tables_of_a_file_and_their_database() {
    let source = "#[derive(Model)]
        #[model(table = \"a\", behaviours(Tracking), database = \"old\")]
        pub struct A { pub id: AId }
        #[derive(Model)]
        #[model(table = \"b\", pk = \"code\", manual_key)]
        pub struct B { pub code: BId }";
    let found = super::check::models_of(source);
    let expected = [("a", "old"), ("b", "default")];
    assert_eq!(found, expected.map(|(t, d)| (t.to_owned(), d.to_owned())));
}
