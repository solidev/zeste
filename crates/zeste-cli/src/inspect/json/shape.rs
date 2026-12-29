//! [`Shape`]: what the values of a JSON column hold, every row merged.

use std::collections::BTreeMap;

use serde_json::Value;

/// The values seen at one place: how many of each kind, and, for lists
/// and objects, what they hold.
#[derive(Debug, Default, Clone)]
pub(super) struct Shape {
    /// How many values were seen here.
    pub seen: u64,
    pub nulls: u64,
    pub bools: u64,
    pub integers: u64,
    /// The largest integer seen, in magnitude: an `i32` or an `i64`.
    pub widest: u64,
    pub floats: u64,
    pub texts: u64,
    pub lists: u64,
    /// The elements of the lists, merged.
    pub items: Option<Box<Shape>>,
    pub objects: u64,
    /// Each key of the objects, merged.
    pub keys: BTreeMap<String, Shape>,
}

impl Shape {
    /// `value` merged into what was seen.
    pub fn add(&mut self, value: &Value) {
        self.seen += 1;
        match value {
            Value::Null => self.nulls += 1,
            Value::Bool(_) => self.bools += 1,
            Value::Number(n) => match n.as_i64() {
                Some(i) => {
                    self.integers += 1;
                    self.widest = self.widest.max(i.unsigned_abs());
                }
                None => self.floats += 1,
            },
            Value::String(_) => self.texts += 1,
            Value::Array(items) => {
                self.lists += 1;
                let shape = self.items.get_or_insert_with(Box::default);
                for item in items {
                    shape.add(item);
                }
            }
            Value::Object(map) => {
                self.objects += 1;
                for (key, value) in map {
                    self.keys.entry(key.clone()).or_default().add(value);
                }
            }
        }
    }

    /// The kinds seen, nulls left out: one for a value of one type.
    pub fn kinds(&self) -> usize {
        let numbers = self.integers + self.floats;
        [self.bools, numbers, self.texts, self.lists, self.objects]
            .iter()
            .filter(|n| **n > 0)
            .count()
    }

    /// The values here are all the same kind and their keys many: a map
    /// rather than a struct (price columns, gammes).
    pub fn is_map(&self) -> bool {
        const MANY: usize = 12;
        self.objects > 0
            && self.keys.len() >= MANY
            && self.keys.values().all(|v| v.kinds() <= 1)
            && self
                .keys
                .values()
                .map(Shape::scalar_kind)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == 1
    }

    /// The kind of a value of one kind, for telling values alike.
    fn scalar_kind(&self) -> &'static str {
        match () {
            _ if self.objects > 0 => "object",
            _ if self.lists > 0 => "list",
            _ if self.texts > 0 => "text",
            _ if self.floats > 0 => "number",
            _ if self.integers > 0 => "number",
            _ if self.bools > 0 => "bool",
            _ => "null",
        }
    }
}
