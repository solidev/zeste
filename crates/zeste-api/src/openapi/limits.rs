//! What a value of a body may be besides its type
//! (`#[schema(max_length = 254, format = "email")]`): [`Limits`], written
//! in the schema and checked on what was sent. [`Mistakes`] walks the
//! body with the types ([`JsonSchema::check`]) and gathers what is refused,
//! each at its place; a value of another type is left to serde, which says
//! it.

mod format;
mod kinds;

pub use format::Format;
pub use kinds::{NumberLimits, TextLimits, WholeLimits};

use serde_json::{Value, json};

use super::JsonSchema;
use crate::{FieldErrors, Message, Msg};

/// A number a value is compared with: an integer exactly, another as JSON
/// reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bound {
    /// An integer.
    Int(i64),
    /// Another number.
    Float(f64),
}

impl Bound {
    /// The bound as JSON writes it.
    fn json(self) -> Value {
        match self {
            Bound::Int(n) => json!(n),
            Bound::Float(n) => json!(n),
        }
    }

    /// `number` compared with it; `None` for one that has no order.
    fn compared(self, number: &serde_json::Number) -> Option<std::cmp::Ordering> {
        let whole = number.as_i64().map(i128::from);
        let whole = whole.or_else(|| number.as_u64().map(i128::from));
        match (self, whole) {
            (Bound::Int(n), Some(sent)) => Some(sent.cmp(&i128::from(n))),
            (Bound::Int(n), None) => number.as_f64()?.partial_cmp(&(n as f64)),
            (Bound::Float(n), _) => number.as_f64()?.partial_cmp(&n),
        }
    }
}

impl std::fmt::Display for Bound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Bound::Int(n) => n.fmt(f),
            Bound::Float(n) => n.fmt(f),
        }
    }
}

/// What a field's value may be: a text's length, a number's bounds, a
/// format. A list's are each item's.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Limits {
    /// A text of at most so many characters.
    pub max_length: Option<usize>,
    /// A text of at least so many characters.
    pub min_length: Option<usize>,
    /// The smallest number.
    pub min: Option<Bound>,
    /// The largest number.
    pub max: Option<Bound>,
    /// What the text or the number is.
    pub format: Option<Format>,
}

impl Limits {
    /// No limit.
    pub const NONE: Limits = Limits {
        max_length: None,
        min_length: None,
        min: None,
        max: None,
        format: None,
    };

    /// What of `value`, a text or a number, is refused.
    fn refused(&self, value: &Value) -> Vec<Message> {
        let mut out: Vec<Message> = Vec::new();
        match value {
            Value::String(text) => {
                let length = text.chars().count();
                if let Some(max) = self.max_length.filter(|max| length > *max) {
                    out.push(Msg::MaxLength { max }.into());
                }
                if let Some(min) = self.min_length.filter(|min| length < *min) {
                    out.push(Msg::MinLength { min }.into());
                }
                out.extend(self.format.and_then(|f| f.refused(text)).map(Message::from));
            }
            Value::Number(number) => {
                let is = |bound: Option<Bound>, wrong| {
                    bound.filter(|bound| bound.compared(number) == Some(wrong))
                };
                if let Some(min) = is(self.min, std::cmp::Ordering::Less) {
                    let min = min.to_string();
                    out.push(Msg::MinValue { min }.into());
                }
                if let Some(max) = is(self.max, std::cmp::Ordering::Greater) {
                    let max = max.to_string();
                    out.push(Msg::MaxValue { max }.into());
                }
            }
            _ => {}
        }
        out
    }
}

/// `schema` with what `limits` say: on a list's items, on what an `Option`
/// holds.
pub fn limited(mut schema: Value, limits: &Limits) -> Value {
    place(&mut schema, limits);
    schema
}

fn place(schema: &mut Value, limits: &Limits) {
    if let Some(items) = schema.get_mut("items") {
        return place(items, limits);
    }
    if let Some(branches) = schema.get_mut("anyOf").and_then(Value::as_array_mut) {
        for branch in branches.iter_mut().filter(|b| b["type"] != "null") {
            place(branch, limits);
        }
        return;
    }
    let said = [
        ("maxLength", limits.max_length.map(|n| json!(n))),
        ("minLength", limits.min_length.map(|n| json!(n))),
        ("minimum", limits.min.map(Bound::json)),
        ("maximum", limits.max.map(Bound::json)),
        ("format", limits.format.map(|format| json!(format.word()))),
    ];
    for (key, value) in said {
        if let Some(value) = value {
            schema[key] = value;
        }
    }
}

/// A step from the body to a value: an object's key, a list's index.
#[derive(Debug, Clone, Copy)]
enum Step<'a> {
    Key(&'a str),
    Index(usize),
}

impl Step<'_> {
    fn text(&self) -> String {
        match self {
            Step::Key(key) => (*key).to_owned(),
            Step::Index(index) => index.to_string(),
        }
    }
}

/// What a body holds that its types' limits refuse, each at its place.
#[derive(Debug, Default)]
pub struct Mistakes<'a> {
    path: Vec<Step<'a>>,
    found: Vec<(Vec<Step<'a>>, Message)>,
}

impl<'a> Mistakes<'a> {
    /// The mistakes of `sent`, read as a `T`.
    pub(crate) fn of<T: JsonSchema + ?Sized>(sent: &'a Value) -> Mistakes<'a> {
        let mut mistakes = Mistakes::default();
        T::check(sent, &mut mistakes);
        mistakes
    }

    /// Goes to the value of `sent` under one of `names` (a field's, and
    /// its aliases), or, when serde reads a struct from a list, at
    /// `index`; [`Mistakes::leave`] comes back.
    pub fn enter(&mut self, sent: &'a Value, names: &[&'a str], index: usize) -> Option<&'a Value> {
        let (name, value) = match sent {
            Value::Object(keys) => names
                .iter()
                .find_map(|name| keys.get(*name).map(|value| (Step::Key(name), value)))?,
            Value::Array(items) => {
                let name = names.first().map_or(Step::Index(index), |n| Step::Key(n));
                (name, items.get(index)?)
            }
            _ => return None,
        };
        self.path.push(name);
        Some(value)
    }

    /// Back from the value [`Mistakes::enter`] went to.
    pub fn leave(&mut self) {
        self.path.pop();
    }

    /// Each item of the list `sent`, checked as a `T`.
    pub fn items<T: JsonSchema + ?Sized>(&mut self, sent: &'a Value) {
        for (index, item) in sent.as_array().into_iter().flatten().enumerate() {
            self.path.push(Step::Index(index));
            T::check(item, self);
            self.leave();
        }
    }

    /// Each value of the map `sent`, checked as a `T`.
    pub fn values<T: JsonSchema + ?Sized>(&mut self, sent: &'a Value) {
        for (key, value) in sent.as_object().into_iter().flatten() {
            self.path.push(Step::Key(key));
            T::check(value, self);
            self.leave();
        }
    }

    /// The item `index` of the tuple `sent`, checked as a `T`.
    pub(super) fn item<T: JsonSchema + ?Sized>(&mut self, sent: &'a Value, index: usize) {
        if let Some(item) = sent.get(index) {
            self.path.push(Step::Index(index));
            T::check(item, self);
            self.leave();
        }
    }

    /// `sent` held to `limits`; each item of a list.
    pub fn limits(&mut self, sent: &'a Value, limits: &Limits) {
        if let Value::Array(items) = sent {
            for (index, item) in items.iter().enumerate() {
                self.path.push(Step::Index(index));
                self.limits(item, limits);
                self.leave();
            }
            return;
        }
        for message in limits.refused(sent) {
            self.add(message);
        }
    }

    /// Refuses the value the walk is at.
    pub fn add(&mut self, message: impl Into<Message>) {
        self.found.push((self.path.clone(), message.into()));
    }

    /// Every mistake, its place as keys joined by `.` (`lines.0.label`),
    /// and its English: for the test of a `check` written by hand.
    pub fn flat(self) -> Vec<(String, String)> {
        let text = |message: Message| message.text(&crate::messages::English).into_owned();
        let found = self.found.into_iter();
        found
            .map(|(path, message)| {
                let steps: Vec<String> = path.iter().map(Step::text).collect();
                (steps.join("."), text(message))
            })
            .collect()
    }

    /// The mistakes added to `errors`, under `field` when they are of an
    /// input's. A mistake in the whole body (a body that is a text) is
    /// answered as one.
    pub(crate) fn add_to(self, errors: &mut FieldErrors, field: Option<&str>) -> Option<Message> {
        let mut whole = None;
        for (path, message) in self.found {
            let steps = path.iter().map(Step::text);
            let path: Vec<String> = field.map(str::to_owned).into_iter().chain(steps).collect();
            match path.is_empty() {
                true => whole = whole.or(Some(message)),
                false => errors.add_at(&path, message),
            }
        }
        whole
    }

    /// The first mistake, its place without indexes (`lines[].label`), so
    /// that rows group, and its English.
    fn first(self) -> Option<(String, String)> {
        let (path, message) = self.found.into_iter().next()?;
        let mut place = String::new();
        for step in path {
            match step {
                Step::Index(_) => place.push_str("[]"),
                Step::Key(key) if place.is_empty() => place.push_str(key),
                Step::Key(key) => {
                    place.push('.');
                    place.push_str(key);
                }
            }
        }
        Some((place, message.text(&crate::messages::English).into_owned()))
    }
}

/// What `zeste dbcheck` holds a JSON column's rows to, besides their type:
/// `LimitsOf::<Json<T>>::CHECK` (with [`NotLimited`] in scope, for every
/// other column type).
#[doc(hidden)]
pub struct LimitsOf<T>(std::marker::PhantomData<fn() -> T>);

impl<T: JsonSchema> LimitsOf<zeste_query::Json<T>> {
    /// `T`'s limits.
    pub const CHECK: Option<zeste_query::json::check::JsonLimits> =
        Some(|value| Mistakes::of::<T>(value).first());
}

/// What [`LimitsOf`] gives a type that is not a JSON column's: none.
#[doc(hidden)]
pub trait NotLimited {
    /// No check.
    const CHECK: Option<zeste_query::json::check::JsonLimits> = None;
}

impl<T> NotLimited for LimitsOf<T> {}
