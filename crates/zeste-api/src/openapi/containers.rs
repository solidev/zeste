//! The schemas of what holds other values: `Option` (nullable), lists,
//! slices and arrays, sets (unique items), maps (by their keys' schema),
//! the pointers that serde sends as what they point to, tuples (a list of
//! fixed items). Each is built from its items' schemas.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::{Components, JsonKey, JsonSchema, Mistakes, ObjectSchema};

impl<T: JsonSchema> JsonSchema for Option<T> {
    fn schema(components: &mut Components) -> Value {
        let inner = T::schema(components);
        nullable(inner)
    }

    fn read_schema(components: &mut Components) -> Value {
        nullable(T::read_schema(components))
    }

    fn check<'a>(sent: &'a Value, mistakes: &mut Mistakes<'a>) {
        T::check(sent, mistakes)
    }

    const ANY_JSON: bool = T::ANY_JSON;

    fn schema_name() -> String {
        format!("Nullable_{}", T::schema_name())
    }
}

/// `schema`, or `null`: the short form where it exists,
/// `"type": ["string", "null"]`. A schema of a few values (`enum`) gets
/// `null` among them too, since `enum` holds whatever the type says.
pub fn nullable(inner: Value) -> Value {
    match inner.get("type").and_then(Value::as_str) {
        Some("null") => inner,
        Some(name) if inner.get("$ref").is_none() && inner.get("const").is_none() => {
            let mut schema = inner.clone();
            schema["type"] = json!([name, "null"]);
            if let Some(values) = schema.get_mut("enum").and_then(Value::as_array_mut)
                && !values.contains(&Value::Null)
            {
                values.push(Value::Null);
            }
            schema
        }
        _ => json!({ "anyOf": [inner, { "type": "null" }] }),
    }
}

impl<T: JsonSchema> JsonSchema for Vec<T> {
    fn schema(components: &mut Components) -> Value {
        json!({ "type": "array", "items": T::schema(components) })
    }

    fn read_schema(components: &mut Components) -> Value {
        json!({ "type": "array", "items": T::read_schema(components) })
    }

    fn check<'a>(sent: &'a Value, mistakes: &mut Mistakes<'a>) {
        mistakes.items::<T>(sent)
    }

    const ANY_JSON: bool = T::ANY_JSON;

    fn schema_name() -> String {
        format!("Array_of_{}", T::schema_name())
    }
}

/// A set of permission levels: their values in small letters, each once.
impl<L: zeste_query::Levels> JsonSchema for zeste_query::LevelSet<L> {
    fn schema(_: &mut Components) -> Value {
        let names: Vec<String> = L::ALL
            .iter()
            .map(|level| zeste_query::TextChoices::value(level).to_lowercase())
            .collect();
        json!({ "type": "array", "uniqueItems": true, "items": { "type": "string", "enum": names } })
    }
}

impl<T: JsonSchema> JsonSchema for [T] {
    fn schema(components: &mut Components) -> Value {
        Vec::<T>::schema(components)
    }

    fn read_schema(components: &mut Components) -> Value {
        Vec::<T>::read_schema(components)
    }

    fn check<'a>(sent: &'a Value, mistakes: &mut Mistakes<'a>) {
        mistakes.items::<T>(sent)
    }

    const ANY_JSON: bool = T::ANY_JSON;

    fn schema_name() -> String {
        Vec::<T>::schema_name()
    }
}

impl<T: JsonSchema, const N: usize> JsonSchema for [T; N] {
    fn schema(components: &mut Components) -> Value {
        json!({ "type": "array", "items": T::schema(components), "minItems": N, "maxItems": N })
    }

    fn read_schema(components: &mut Components) -> Value {
        json!({ "type": "array", "items": T::read_schema(components), "minItems": N, "maxItems": N })
    }

    fn check<'a>(sent: &'a Value, mistakes: &mut Mistakes<'a>) {
        mistakes.items::<T>(sent)
    }

    const ANY_JSON: bool = T::ANY_JSON;

    fn schema_name() -> String {
        format!("Array_{N}_of_{}", T::schema_name())
    }
}

impl<T: JsonSchema, S> JsonSchema for std::collections::HashSet<T, S> {
    fn schema(components: &mut Components) -> Value {
        json!({ "type": "array", "items": T::schema(components), "uniqueItems": true })
    }

    fn read_schema(components: &mut Components) -> Value {
        json!({ "type": "array", "items": T::read_schema(components), "uniqueItems": true })
    }

    fn check<'a>(sent: &'a Value, mistakes: &mut Mistakes<'a>) {
        mistakes.items::<T>(sent)
    }

    const ANY_JSON: bool = T::ANY_JSON;

    fn schema_name() -> String {
        format!("Set_of_{}", T::schema_name())
    }
}

impl<T: JsonSchema> JsonSchema for std::collections::BTreeSet<T> {
    fn schema(components: &mut Components) -> Value {
        std::collections::HashSet::<T>::schema(components)
    }

    fn read_schema(components: &mut Components) -> Value {
        std::collections::HashSet::<T>::read_schema(components)
    }

    fn check<'a>(sent: &'a Value, mistakes: &mut Mistakes<'a>) {
        mistakes.items::<T>(sent)
    }

    const ANY_JSON: bool = T::ANY_JSON;

    fn schema_name() -> String {
        std::collections::HashSet::<T>::schema_name()
    }
}

/// A map: an object of any keys, each value of the map's type (as it is
/// read, or sent).
fn map_schema<K: JsonKey, V: JsonSchema>(components: &mut Components, read: bool) -> Value {
    let values = match read {
        true => V::read_schema(components),
        false => V::schema(components),
    };
    let mut schema = json!({ "type": "object", "additionalProperties": values });
    if let Some(names) = K::names() {
        schema["propertyNames"] = names;
    }
    schema
}

impl<K: JsonKey, V: JsonSchema, S> JsonSchema for std::collections::HashMap<K, V, S> {
    fn schema(components: &mut Components) -> Value {
        map_schema::<K, V>(components, false)
    }

    fn read_schema(components: &mut Components) -> Value {
        map_schema::<K, V>(components, true)
    }

    fn check<'a>(sent: &'a Value, mistakes: &mut Mistakes<'a>) {
        mistakes.values::<V>(sent)
    }

    const ANY_JSON: bool = V::ANY_JSON;

    fn schema_name() -> String {
        format!("Map_of_{}", V::schema_name())
    }
}

impl<K: JsonKey, V: JsonSchema> JsonSchema for BTreeMap<K, V> {
    fn schema(components: &mut Components) -> Value {
        map_schema::<K, V>(components, false)
    }

    fn read_schema(components: &mut Components) -> Value {
        map_schema::<K, V>(components, true)
    }

    fn check<'a>(sent: &'a Value, mistakes: &mut Mistakes<'a>) {
        mistakes.values::<V>(sent)
    }

    const ANY_JSON: bool = V::ANY_JSON;

    fn schema_name() -> String {
        format!("Map_of_{}", V::schema_name())
    }
}

/// Any object: refused as an action's answer or body, as a `Value` is.
/// `additionalProperties: true` said: a TypeScript generator reads a bare
/// `{"type": "object"}` as an object with no key (`Record<string, never>`).
impl JsonSchema for Map<String, Value> {
    fn schema(_: &mut Components) -> Value {
        json!({ "type": "object", "additionalProperties": true })
    }

    const ANY_JSON: bool = true;
}

impl<K: JsonKey, V: JsonSchema, S> ObjectSchema for std::collections::HashMap<K, V, S> {}

impl<K: JsonKey, V: JsonSchema> ObjectSchema for BTreeMap<K, V> {}

impl ObjectSchema for Map<String, Value> {}

impl<T: ObjectSchema> ObjectSchema for Option<T> {}

/// A pointer: what it points to, as serde sends it.
macro_rules! pointer {
    ($($ptr:ty),+) => {
        $(impl<T: JsonSchema + ?Sized> JsonSchema for $ptr {
            fn schema(components: &mut Components) -> Value {
                T::schema(components)
            }

            fn read_schema(components: &mut Components) -> Value {
                T::read_schema(components)
            }

            fn check<'a>(sent: &'a Value, mistakes: &mut Mistakes<'a>) {
                T::check(sent, mistakes)
            }

            const ANY_JSON: bool = T::ANY_JSON;

            fn schema_name() -> String {
                T::schema_name()
            }
        }
        impl<T: ObjectSchema + ?Sized> ObjectSchema for $ptr {})+
    };
}

pointer!(&T, Box<T>, std::sync::Arc<T>, std::rc::Rc<T>);

impl<T: JsonSchema + ToOwned + ?Sized> JsonSchema for std::borrow::Cow<'_, T> {
    fn schema(components: &mut Components) -> Value {
        T::schema(components)
    }

    fn read_schema(components: &mut Components) -> Value {
        T::read_schema(components)
    }

    fn check<'a>(sent: &'a Value, mistakes: &mut Mistakes<'a>) {
        T::check(sent, mistakes)
    }

    const ANY_JSON: bool = T::ANY_JSON;

    fn schema_name() -> String {
        T::schema_name()
    }
}

/// A tuple: an array of so many items, each of its type.
macro_rules! tuple {
    ($(($($name:ident),+)),+) => {
        $(impl<$($name: JsonSchema),+> JsonSchema for ($($name,)+) {
            fn schema(components: &mut Components) -> Value {
                let items = vec![$($name::schema(components)),+];
                let n = items.len();
                json!({ "type": "array", "prefixItems": items, "minItems": n, "maxItems": n })
            }

            fn read_schema(components: &mut Components) -> Value {
                let items = vec![$($name::read_schema(components)),+];
                let n = items.len();
                json!({ "type": "array", "prefixItems": items, "minItems": n, "maxItems": n })
            }

            fn check<'a>(sent: &'a Value, mistakes: &mut Mistakes<'a>) {
                let mut index = 0;
                $(mistakes.item::<$name>(sent, index); index += 1;)+
                let _ = index;
            }

            fn schema_name() -> String {
                let names: Vec<String> = vec![$($name::schema_name()),+];
                format!("Tuple_of_{}", names.join("_and_"))
            }
        })+
    };
}

tuple!(
    (A),
    (A, B),
    (A, B, C),
    (A, B, C, D),
    (A, B, C, D, E),
    (A, B, C, D, E, F),
    (A, B, C, D, E, F, G),
    (A, B, C, D, E, F, G, H)
);
