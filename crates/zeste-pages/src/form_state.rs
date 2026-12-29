//! [`FormState`]: a form as its template shows it again: the values sent
//! (or the object's, to change it), and the errors of each field.

use serde_json::Value;
use zeste::api::serde::Serialize;

/// A form's values and errors, for its template: what was sent, written
/// back escaped (`value="{{ form.value("title") }}"`), and each field's
/// message beside it (`{% if let Some(e) = form.error("title") %}`).
#[derive(Debug, Clone, Default)]
pub struct FormState {
    values: Vec<(String, String)>,
    errors: Vec<(String, String)>,
}

/// The key of the errors of no field (two fields that must be unique
/// together): DRF's `non_field_errors`.
const NON_FIELD: &str = "non_field_errors";

impl FormState {
    /// An empty form: a creation's.
    pub fn new() -> FormState {
        FormState::default()
    }

    /// A form filled from an object (a serializer's output, a model that
    /// serializes, a struct of its own): each field a text, a list each of
    /// its items, a null an empty text. A change's form.
    pub fn of(object: &impl Serialize) -> FormState {
        let mut values = Vec::new();
        if let Ok(Value::Object(fields)) = serde_json::to_value(object) {
            for (name, value) in fields {
                match value {
                    Value::Array(items) => {
                        values.extend(items.iter().map(|item| (name.clone(), text(item))));
                    }
                    other => values.push((name, text(&other))),
                }
            }
        }
        FormState {
            values,
            errors: Vec::new(),
        }
    }

    /// The form as it was sent, with the errors that refused it.
    pub(super) fn refused(values: Vec<(String, String)>, errors: Vec<(String, String)>) -> Self {
        FormState { values, errors }
    }

    /// The value of `name` (the first, when it has several); `""` when it
    /// has none.
    pub fn value(&self, name: &str) -> &str {
        self.values
            .iter()
            .find(|(n, _)| n == name)
            .map_or("", |(_, v)| v.as_str())
    }

    /// Every value of `name`: a list's, a `<select multiple>`'s.
    pub fn values(&self, name: &str) -> Vec<&str> {
        self.values
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
            .collect()
    }

    /// Whether the checkbox `name` is ticked (`true`).
    pub fn checked(&self, name: &str) -> bool {
        self.value(name) == "true"
    }

    /// Whether `option` is among `name`'s values: an `<option>` selected.
    pub fn selected(&self, name: &str, option: &str) -> bool {
        self.values(name).contains(&option)
    }

    /// The first error of `name`, if any.
    pub fn error(&self, name: &str) -> Option<&str> {
        self.errors
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, m)| m.as_str())
    }

    /// Every error of `name`.
    pub fn errors(&self, name: &str) -> Vec<&str> {
        self.errors
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, m)| m.as_str())
            .collect()
    }

    /// The errors of no field: values that must be unique together.
    pub fn non_field_errors(&self) -> Vec<&str> {
        self.errors(NON_FIELD)
    }

    /// Whether the form was refused.
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }

    /// Sets a value: a default of the creation's form.
    pub fn with(mut self, name: &str, value: impl ToString) -> FormState {
        self.values.retain(|(n, _)| n != name);
        self.values.push((name.to_owned(), value.to_string()));
        self
    }

    /// Adds an error of the page's own (a check the input does not make).
    pub fn add_error(&mut self, name: &str, message: &str) {
        self.errors.push((name.to_owned(), message.to_owned()));
    }
}

/// A JSON value as a form's text.
fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}
