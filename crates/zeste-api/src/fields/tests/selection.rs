//! The top-level selection: `fields`, `omit`, `include`, the aliases and
//! prefixes, the names a set does not know.

use crate::fields::*;

static DEFS: &[FieldDef] = &[
    FieldDef::new("id").mandatory(),
    FieldDef::new("name").mandatory(),
    FieldDef::new("code"),
    FieldDef::new("flags"),
    FieldDef::new("reviewed_at"),
    FieldDef::new("details").on_request(),
    FieldDef::new("review")
        .on_request()
        .implies(&["flags", "reviewed_at"]),
];

static ALIASES: &[Alias] = &[
    Alias::name("reviewing", &["review"]),
    Alias::name("code_x", &["flags"]),
    Alias::prefix("code_", &["code"]),
    Alias::prefix("flag_", &["flags"]),
    Alias::prefix("flag_r", &["reviewed_at"]),
    // A field's name is the field: no prefix matches it.
    Alias::prefix("detail", &["code"]),
];

fn select(query: &str) -> Vec<&'static str> {
    FieldSet::from_params(
        DEFS,
        ALIASES,
        &QueryParams::parse(query),
        UnknownFields::Reject,
        None,
    )
    .unwrap()
    .names()
}

#[test]
fn selection_table() {
    let cases: &[(&str, &[&str])] = &[
        // No `fields`: everything but the on-request fields.
        ("", &["id", "name", "code", "flags", "reviewed_at"]),
        (
            "include=details",
            &["id", "name", "code", "flags", "reviewed_at", "details"],
        ),
        ("omit=code,flags", &["id", "name", "reviewed_at"]),
        // `fields`: those and the mandatory ones.
        ("fields=code", &["id", "name", "code"]),
        ("fields=code,details", &["id", "name", "code", "details"]),
        // An empty `fields=` keeps only the mandatory fields.
        ("fields=", &["id", "name"]),
        ("fields=,,", &["id", "name"]),
        // A selected field brings what it implies.
        (
            "fields=review",
            &["id", "name", "flags", "reviewed_at", "review"],
        ),
        (
            "include=review",
            &["id", "name", "code", "flags", "reviewed_at", "review"],
        ),
        // With `fields`, `include` adds to them.
        (
            "fields=code&include=details",
            &["id", "name", "code", "details"],
        ),
        // `omit` wins over everything, mandatory and implied included.
        ("omit=name", &["id", "code", "flags", "reviewed_at"]),
        (
            "fields=review&omit=flags,id",
            &["name", "reviewed_at", "review"],
        ),
        // Spaces around names are ignored.
        (
            "fields=%20code%20,%20flags",
            &["id", "name", "code", "flags"],
        ),
        // A name given twice is one.
        ("fields=code,code", &["id", "name", "code"]),
    ];
    for (query, expected) in cases {
        assert_eq!(&select(query), expected, "?{query}");
    }
}

#[test]
fn aliases_bring_their_fields() {
    let cases: &[(&str, &[&str])] = &[
        // An alias is its fields, which bring what they imply.
        (
            "fields=reviewing",
            &["id", "name", "flags", "reviewed_at", "review"],
        ),
        (
            "include=reviewing",
            &["id", "name", "code", "flags", "reviewed_at", "review"],
        ),
        // A prefix: every longer name starting with it, once.
        ("fields=code_a,code_b", &["id", "name", "code"]),
        // Every matching prefix.
        (
            "fields=flag_review",
            &["id", "name", "flags", "reviewed_at"],
        ),
        // An alias wins over the prefixes.
        ("fields=code_x", &["id", "name", "flags"]),
        // A field wins over the prefixes.
        ("fields=details", &["id", "name", "details"]),
        // In `omit`, what it brings is omitted.
        ("omit=code_a,flag_x", &["id", "name", "reviewed_at"]),
    ];
    for (query, expected) in cases {
        assert_eq!(&select(query), expected, "?{query}");
    }
    // The prefix alone is no match.
    let err = FieldSet::from_params(
        DEFS,
        ALIASES,
        &QueryParams::parse("fields=flag_"),
        UnknownFields::Reject,
        None,
    )
    .unwrap_err();
    assert_eq!(err.to_string(), "Unknown field(s): flag_.");
    // No selection, no filters.
    let err = FieldSet::from_params(
        DEFS,
        ALIASES,
        &QueryParams::parse("fields=reviewing[id]"),
        UnknownFields::Ignore,
        None,
    )
    .unwrap_err();
    assert!(
        err.to_string()
            .contains("`reviewing` is an alias of `review`"),
        "{err}"
    );
}

#[test]
fn unknown_names_are_rejected_or_ignored() {
    let params = QueryParams::parse("fields=code,nope&omit=zzz&include=aaa");
    let err = FieldSet::from_params(DEFS, &[], &params, UnknownFields::Reject, None).unwrap_err();
    assert_eq!(err.to_string(), "Unknown field(s): aaa, nope, zzz.");

    let set = FieldSet::from_params(DEFS, &[], &params, UnknownFields::Ignore, None).unwrap();
    assert_eq!(set.names(), vec!["id", "name", "code"]);
}

#[test]
fn fixed_selection_for_nested_serializers() {
    let set = FieldSet::only(DEFS, &["id", "code"]);
    assert_eq!(set.names(), vec!["id", "code"]);
    assert!(set.has("code") && !set.has("name"));
}
