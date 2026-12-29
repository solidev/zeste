//! Inside nested fields: the grammar of `fields`, a selection inside a
//! nested field, what it allows, its aliases, what the user may read, the
//! paths a mode hides, the filters of a nested list.

use crate::fields::reader::parse;
use crate::fields::*;
use crate::params::Parser;
use crate::params::RawParams as _;

// A storage, its client (which has a parent client and a logo), its labels.

fn staff(user: Option<&Identity>) -> bool {
    user.is_some_and(|u| u.is_staff)
}

static LOGO: &[FieldDef] = &[
    FieldDef::new("id").mandatory(),
    FieldDef::new("url"),
    FieldDef::new("size").on_request(),
];

static CLIENT: &[FieldDef] = &[
    FieldDef::new("id").mandatory(),
    FieldDef::new("name"),
    FieldDef::new("code"),
    FieldDef::new("cvva").on_request(),
    FieldDef::new("siret").on_request().readable(staff),
    FieldDef::new("iban").on_request(),
    FieldDef::new("logo_details")
        .on_request()
        .nested(NestedDef::new(|| LOGO)),
    FieldDef::new("parent_details")
        .on_request()
        .nested(NestedDef::new(|| CLIENT).allow_all()),
];

static LABEL: &[FieldDef] = &[
    FieldDef::new("id").mandatory(),
    FieldDef::new("name"),
    FieldDef::new("kind"),
    FieldDef::new("distance").default_with("near"),
];

fn label_filters() -> Vec<String> {
    vec!["type".into(), "ids".into(), "ordering".into()]
}

fn check_labels(params: &QueryParams) -> Result<(), ApiError> {
    let mut parser = Parser::new(params);
    let _: Option<Vec<i64>> = parser.numbers(&["ids"]);
    parser.finish()
}

static CLIENT_ALIASES: &[Alias] = &[
    Alias::name("identity", &["cvva", "siret"]),
    Alias::name("money", &["iban"]),
    Alias::prefix("logo_", &["logo_details"]),
];

static STORAGE_ALIASES: &[Alias] = &[Alias::name("labels", &["labels_details"])];

static STORAGE: &[FieldDef] = &[
    FieldDef::new("id").mandatory(),
    FieldDef::new("name"),
    FieldDef::new("client_details").nested(
        NestedDef::new(|| CLIENT)
            .aliases(|| CLIENT_ALIASES)
            .selection(&["id", "name"])
            .allow(&["cvva", "code", "logo_details", "siret", "parent_details"]),
    ),
    FieldDef::new("labels_details")
        .on_request()
        .nested(NestedDef::new(|| LABEL).filters(NestedFilters {
            names: label_filters,
            check: check_labels,
        })),
    FieldDef::new("near_distance").default_with("near"),
];

fn storage(query: &str, user: Option<&Identity>) -> Result<FieldSet, ApiError> {
    FieldSet::from_params(
        STORAGE,
        STORAGE_ALIASES,
        &QueryParams::parse(query),
        UnknownFields::Reject,
        user,
    )
}

/// The selection as text: `id,client_details[id,name]`.
fn show(set: &FieldSet, user: Option<&Identity>) -> String {
    show_with(set, user, &QueryParams::parse(""))
}

/// The same, for a request with these parameters (`default_with`).
fn show_with(set: &FieldSet, user: Option<&Identity>, params: &QueryParams) -> String {
    set.names()
        .into_iter()
        .map(|name| {
            let def = set.defs.iter().find(|d| d.name == name).unwrap();
            let mut out = name.to_owned();
            if let Some(params) = set.filters(name) {
                let pairs: Vec<String> = params
                    .pairs()
                    .into_iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect();
                out += &format!("({})", pairs.join(";"));
            }
            if def.nested.is_some() {
                out += &format!(
                    "[{}]",
                    show_with(&set.child(name, user, params), user, params)
                );
            }
            out
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn nested(query: &str) -> String {
    let params = QueryParams::parse(query);
    show_with(&storage(query, None).unwrap(), None, &params)
}

/// `default_with = "near"`: on request, but sent by default when the
/// request has `near`, at every level; `fields` and `omit` still
/// decide.
#[test]
fn a_parameter_sends_a_field_by_default() {
    assert_eq!(nested(""), "id,name,client_details[id,name]");
    assert_eq!(
        nested("near=1,2,3"),
        "id,name,client_details[id,name],near_distance"
    );
    // An empty value is no parameter, as django-filter reads it.
    assert_eq!(nested("near="), "id,name,client_details[id,name]");
    assert_eq!(nested("near=1,2,3&fields=id,name"), "id,name");
    assert_eq!(
        nested("near=1,2,3&omit=near_distance,client_details"),
        "id,name"
    );
    assert_eq!(nested("fields=id,near_distance"), "id,near_distance");
    // Inside a nested field without a fixed selection.
    assert_eq!(
        nested("fields=id,labels_details"),
        "id,labels_details[id,name,kind]"
    );
    assert_eq!(
        nested("near=1&fields=id,labels_details"),
        "id,labels_details[id,name,kind,distance]"
    );
    assert_eq!(
        nested("near=1&fields=id,labels_details[id,name]"),
        "id,labels_details[id,name]"
    );
}

fn error(query: &str) -> String {
    storage(query, None).unwrap_err().to_string()
}

#[test]
fn the_grammar() {
    let item = |name: &str, filters: &[(&str, &str)], sub: Option<Vec<Item>>| Item {
        name: name.into(),
        filters: filters
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect(),
        sub,
    };
    assert_eq!(
        parse("fields", " a , b[c, d.e] ,, f(x=1,2; y = z ).g ").unwrap(),
        vec![
            item("a", &[], None),
            item(
                "b",
                &[],
                Some(vec![
                    item("c", &[], None),
                    item("d", &[], Some(vec![item("e", &[], None)]))
                ])
            ),
            item(
                "f",
                &[("x", "1,2"), ("y", "z")],
                Some(vec![item("g", &[], None)])
            ),
        ]
    );
    assert_eq!(
        parse("fields", "a()[]").unwrap(),
        vec![item("a", &[], Some(vec![]))]
    );
    let errors: &[(&str, &str)] = &[
        ("a[b", "`fields`: a `]` is missing."),
        ("a]", "`fields`: unexpected `]`."),
        ("a(x=1", "`fields`: a `)` is missing."),
        ("a(x)", "`fields`: a filter without `=`: `x`."),
        ("a(=1)", "`fields`: a filter without a name: `=1`."),
        ("a,[b]", "`fields`: a name is missing before `[`."),
        ("a.", "`fields`: a name is missing."),
        ("a[b[c[d[e[f]]]]]", "`fields`: more than 5 levels."),
    ];
    for (raw, message) in errors {
        assert_eq!(
            parse("fields", raw).unwrap_err().to_string(),
            *message,
            "{raw}"
        );
    }
    assert!(parse("fields", "a[b[c[d[e]]]]").is_ok());
    let many = vec!["a"; MAX_ITEMS].join(",");
    assert!(parse("fields", &many).is_ok());
    assert_eq!(
        parse("fields", &format!("{many},b"))
            .unwrap_err()
            .to_string(),
        "`fields`: more than 200 names."
    );
}

#[test]
fn selection_inside_a_nested_field() {
    let cases: &[(&str, &str)] = &[
        // Nothing said: what the derive fixes.
        ("", "id,name,client_details[id,name]"),
        ("fields=id,client_details", "id,client_details[id,name]"),
        // A selection: those and the child's mandatory ones.
        (
            "fields=id,client_details[cvva,code]",
            "id,client_details[id,code,cvva]",
        ),
        (
            "fields=id,client_details.cvva",
            "id,client_details[id,cvva]",
        ),
        // Repeated mentions are merged.
        (
            "fields=client_details.cvva,client_details.code",
            "id,client_details[id,code,cvva]",
        ),
        (
            "fields=client_details,client_details.cvva",
            "id,client_details[id,cvva]",
        ),
        // `include` adds to what the derive sends, even with `fields`.
        (
            "include=client_details[cvva]",
            "id,name,client_details[id,name,cvva]",
        ),
        (
            "fields=id&include=client_details[cvva]",
            "id,client_details[id,name,cvva]",
        ),
        // `omit` inside keeps the field; `omit` of the field removes it.
        ("omit=client_details[name]", "id,name,client_details[id]"),
        ("omit=client_details", "id,name"),
        // Deeper.
        (
            "fields=client_details[logo_details[url]]",
            "id,client_details[id,logo_details[id,url]]",
        ),
        (
            "fields=client_details.logo_details",
            "id,client_details[id,logo_details[id,url]]",
        ),
        // `allow(*)`: everything of the child, on-request fields included.
        (
            "fields=client_details.parent_details[iban,parent_details[code]]",
            "id,client_details[id,parent_details[id,iban,parent_details[id,code]]]",
        ),
    ];
    for (query, expected) in cases {
        assert_eq!(nested(query), *expected, "?{query}");
    }
}

#[test]
fn a_nested_field_reaches_only_what_it_allows() {
    // `iban` is not in `allow(..)`: unknown through `client_details`.
    assert_eq!(
        error("fields=client_details[iban,nope],zzz"),
        "Unknown field(s): client_details.iban, client_details.nope, zzz."
    );
    // `logo_details` allows nothing: its on-request `size` is out of reach.
    assert_eq!(
        error("fields=client_details.logo_details.size"),
        "Unknown field(s): client_details.logo_details.size."
    );
    // Ignored when unknown names are.
    let set = FieldSet::from_params(
        STORAGE,
        STORAGE_ALIASES,
        &QueryParams::parse("fields=client_details[iban,code]"),
        UnknownFields::Ignore,
        None,
    )
    .unwrap();
    assert_eq!(show(&set, None), "id,client_details[id,code]");
    assert_eq!(
        error("fields=name[x]"),
        "`name` is not a nested field: there are no fields to choose inside."
    );
}

#[test]
fn a_nested_serializers_aliases_work_inside_its_field() {
    // `siret` may not be read: `identity` brings `cvva` only.
    assert_eq!(
        nested("fields=client_details[identity,logo_url],labels"),
        "id,client_details[id,cvva,logo_details[id,url]],labels_details[id,name,kind]"
    );
    // What it brings must be in reach, as if named.
    assert_eq!(
        error("fields=client_details[money]"),
        "Unknown field(s): client_details.iban."
    );
    assert!(error("fields=labels(type=bio)").contains("`labels` is an alias"));
    // A serializer's aliases are its own: not the parent's.
    assert_eq!(error("fields=identity"), "Unknown field(s): identity.");
}

#[test]
fn a_field_one_may_not_read_is_absent() {
    let user = Identity {
        id: 1.into(),
        is_staff: true,
        ..Default::default()
    };
    let query = "fields=client_details[siret,parent_details[siret]]";
    assert_eq!(
        show(&storage(query, Some(&user)).unwrap(), Some(&user)),
        "id,client_details[id,siret,parent_details[id,siret]]"
    );
    assert_eq!(nested(query), "id,client_details[id,parent_details[id]]");
}

#[test]
fn a_mode_hides_paths() {
    let mut set = storage("fields=client_details[code,cvva],name", None).unwrap();
    set.hide(&["name", "client_details.cvva"]);
    assert_eq!(show(&set, None), "id,client_details[id,code]");
    // Below a nested field the request says nothing about.
    let mut set = storage("", None).unwrap();
    set.hide(&["client_details.name", "client_details.logo_details.url"]);
    assert_eq!(show(&set, None), "id,name,client_details[id]");
}

#[test]
fn filters_on_a_nested_list() {
    assert_eq!(
        nested("fields=labels_details(type=bio)"),
        "id,labels_details(type=bio)[id,name,kind]"
    );
    assert_eq!(
        nested("fields=labels_details(type=bio)[name],labels_details(ids=1,2)"),
        "id,labels_details(type=bio;ids=1,2)[id,name]"
    );
    assert_eq!(
        nested("fields=id&include=labels_details(type=bio).name"),
        "id,labels_details(type=bio)[id,name,kind]"
    );
    // The same filter with the same value is one.
    assert_eq!(
        nested("fields=labels_details(type=bio),labels_details(type=bio)"),
        "id,labels_details(type=bio)[id,name,kind]"
    );
    let errors: &[(&str, &str)] = &[
        (
            "fields=labels_details(type=bio),labels_details(type=aop)",
            "`labels_details`: the filter `type` is given two values, `bio` and `aop`.",
        ),
        (
            "fields=labels_details(colour=red;size=2)",
            "Unknown filter(s) for `labels_details`: colour, size.",
        ),
        (
            "fields=client_details(type=bio)",
            "`client_details` takes no filters: only a nested list that names them does.",
        ),
        (
            "fields=name(type=bio)",
            "`name` takes no filters: only a nested list that names them does.",
        ),
        (
            "omit=client_details[labels(type=bio)]",
            "`omit`: `labels` has filters, which mean nothing there.",
        ),
    ];
    for (query, message) in errors {
        assert_eq!(error(query), *message, "?{query}");
    }
    // A wrong value: the filterset's error, named by its path.
    let Err(ApiError::Validation(errors)) = storage("fields=labels_details(ids=x)", None) else {
        panic!("expected a validation error");
    };
    assert_eq!(
        errors.keys().collect::<Vec<_>>(),
        vec!["labels_details.ids"]
    );
}
