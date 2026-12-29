use super::*;

#[test]
fn an_object_and_what_it_flattens() {
    let mut components = Components::default();
    let inner = components.named("Inner", |_| {
        json!({ "type": "object", "properties": { "b": { "type": "integer" } }, "required": ["b"] })
    });
    let mut object = Object::new();
    object.property("a", json!({ "type": "string" }), true, Some("The a."));
    object.flatten(&components, inner, false);
    object.flatten(
        &components,
        json!({ "type": "object", "additionalProperties": { "type": "integer" } }),
        false,
    );
    assert_eq!(
        object.build(Some("An object.")),
        json!({
            "type": "object",
            "properties": {
                "a": { "type": "string", "description": "The a." },
                "b": { "type": "integer" }
            },
            "required": ["a", "b"],
            "additionalProperties": { "type": "integer" },
            "description": "An object."
        })
    );
}

#[test]
fn an_optional_flattened_object_requires_nothing() {
    let components = Components::default();
    let mut object = Object::new();
    let inner = json!({ "type": "object", "properties": { "b": { "type": "integer" } }, "required": ["b"] });
    object.flatten(
        &components,
        json!({ "anyOf": [inner, { "type": "null" }] }),
        false,
    );
    assert_eq!(
        object.build(None),
        json!({ "type": "object", "properties": { "b": { "type": "integer" } } })
    );
}

#[test]
fn unit_variants_are_a_string() {
    let mut e = Enum::new(Tagging::External);
    e.variant("open", Content::Unit, false, Some("Open now."));
    e.variant("closed", Content::Unit, false, None);
    assert_eq!(
        e.build(Some("A state.")),
        json!({
            "type": "string",
            "enum": ["open", "closed"],
            "description": "A state.\n\n- `open`: Open now."
        })
    );
}

#[test]
fn the_four_representations() {
    let int = || json!({ "type": "integer" });
    let mut external = Enum::new(Tagging::External);
    external.variant("a", Content::Unit, false, None);
    external.variant("b", Content::Value(int()), false, None);
    assert_eq!(
        external.build(None),
        json!({ "oneOf": [
            { "type": "string", "const": "a" },
            { "type": "object", "properties": { "b": { "type": "integer" } }, "required": ["b"] }
        ] })
    );

    let mut fields = Object::new();
    fields.property("n", int(), true, None);
    let mut internal = Enum::new(Tagging::Internal("kind"));
    internal.variant("a", Content::Unit, false, None);
    internal.variant("b", Content::Fields(fields), false, None);
    assert_eq!(
        internal.build(None),
        json!({ "oneOf": [
            { "type": "object", "properties": { "kind": { "type": "string", "const": "a" } }, "required": ["kind"] },
            { "type": "object",
              "properties": { "kind": { "type": "string", "const": "b" }, "n": { "type": "integer" } },
              "required": ["kind", "n"] }
        ] })
    );

    let mut adjacent = Enum::new(Tagging::Adjacent("t", "c"));
    adjacent.variant("b", Content::Value(int()), false, None);
    assert_eq!(
        adjacent.build(None),
        json!({ "type": "object",
                "properties": { "t": { "type": "string", "const": "b" }, "c": { "type": "integer" } },
                "required": ["t", "c"] })
    );

    let mut untagged = Enum::new(Tagging::Untagged);
    untagged.variant("a", Content::Unit, false, None);
    untagged.variant("b", Content::Value(int()), false, None);
    assert_eq!(
        untagged.build(None),
        json!({ "anyOf": [{ "type": "null" }, { "type": "integer" }] })
    );
}
