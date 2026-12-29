//! What [`Components`] does: naming a schema once and referring to it
//! (`#/components/schemas/<name>`), two types of one name kept apart,
//! and taking back what was added since a [`Mark`] (a schema built
//! aside, to compare). The derives call [`Components::named_type`]; the
//! document reads the schemas when it is written.

use serde_json::{Value, json};

use super::{Added, Components, Mark};

impl Components {
    /// Keeps who may read a field (`readable(..)`): its mark, for the
    /// property's schema ([`READABLE`]). What the `Serializer` derive calls.
    #[doc(hidden)]
    pub fn readable(&mut self, rule: crate::fields::Readable) -> usize {
        self.readable.push(rule);
        self.readable.len() - 1
    }

    /// The schema `name`, built once, as a reference to it. A schema that
    /// refers to itself (a tree) ends there instead of going round.
    pub fn named(&mut self, name: &str, build: impl FnOnce(&mut Components) -> Value) -> Value {
        if !self.schemas.contains_key(name) {
            self.added.push(Added::Schema(name.to_owned()));
            self.schemas.insert(name.to_owned(), Value::Null);
            let schema = build(self);
            self.schemas.insert(name.to_owned(), schema);
        }
        json!({ "$ref": format!("#/components/schemas/{name}") })
    }

    /// The schema of the type `T`, named `name`, built once: what the
    /// derives call. A name already given to another type (a `Data` of
    /// another module) is not shared: this one is named by its whole
    /// path (`my_crate.module.Data`).
    pub fn named_type<T: ?Sized>(
        &mut self,
        name: &str,
        build: impl FnOnce(&mut Components) -> Value,
    ) -> Value {
        let full = std::any::type_name::<T>();
        let name = match self.types.get(name) {
            Some(owner) if *owner != full => component_name(full),
            _ => name.to_owned(),
        };
        let before = self.types.insert(name.clone(), full);
        if before != Some(full) {
            self.added.push(Added::Type(name.clone(), before));
        }
        self.named(&name, build)
    }

    /// Where they are now: what [`Components::undo`] goes back to.
    pub(crate) fn mark(&self) -> Mark {
        Mark {
            added: self.added.len(),
            readable: self.readable.len(),
        }
    }

    /// Takes back what was added since `mark`: a schema built aside,
    /// to compare, without copying them all.
    pub(crate) fn undo(&mut self, mark: Mark) {
        while self.added.len() > mark.added {
            match self.added.pop() {
                Some(Added::Schema(name)) => {
                    self.schemas.remove(&name);
                }
                Some(Added::Type(name, Some(before))) => {
                    self.types.insert(name, before);
                }
                Some(Added::Type(name, None)) => {
                    self.types.remove(&name);
                }
                None => break,
            }
        }
        self.readable.truncate(mark.readable);
    }

    /// The schema a `$ref` of this document points to (or the schema
    /// itself, when it is not a reference): `None` for a schema still
    /// being built, or a reference elsewhere.
    pub fn resolve(&self, schema: &Value) -> Option<Value> {
        match schema.get("$ref").and_then(Value::as_str) {
            Some(reference) => {
                let name = reference.strip_prefix("#/components/schemas/")?;
                self.schemas.get(name).filter(|s| !s.is_null()).cloned()
            }
            None => Some(schema.clone()),
        }
    }
}

/// A type's name as a component's: what OpenAPI allows
/// (`[A-Za-z0-9._-]`), the paths kept, `::` as `.`.
fn component_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while !rest.is_empty() {
        if let Some(tail) = rest.strip_prefix("::") {
            out.push('.');
            rest = tail;
            continue;
        }
        let Some(c) = rest.chars().next() else { break };
        rest = &rest[c.len_utf8()..];
        match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '_' | '.' | '-' => out.push(c),
            ' ' => {}
            _ => out.push('_'),
        }
    }
    out.trim_end_matches('_').to_owned()
}

/// A type's name, without its paths: `Vec<my_crate::Data>` is
/// `Vec_Data`. What [`JsonSchema::schema_name`](super::JsonSchema::schema_name) gives by default.
pub fn short_name(name: &str) -> String {
    let mut shortened = String::with_capacity(name.len());
    let mut word = String::new();
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ':' && chars.peek() == Some(&':') {
            chars.next();
            word.clear();
        } else if c.is_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            shortened.push_str(&word);
            word.clear();
            shortened.push(c);
        }
    }
    shortened.push_str(&word);
    component_name(&shortened)
}
