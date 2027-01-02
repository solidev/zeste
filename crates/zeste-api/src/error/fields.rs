//! [`FieldErrors`]: an input's errors, as DRF answers them: each field's
//! messages, or, for a JSON field, the errors of its keys and indexes
//! (`{"stats": {"storages_6m": {"1": ["A valid integer is required."]}}}`).

use std::collections::BTreeMap;

use serde::Serialize;

use crate::Message;

/// The errors of fields: a list of messages, or errors by key (a field's
/// name, a JSON key, a list's index). What [`ApiError::Validation`]
/// holds, always by key at its top.
///
/// [`ApiError::Validation`]: super::ApiError::Validation
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum FieldErrors {
    /// The messages of one field (or key).
    List(Vec<Message>),
    /// The errors by key.
    Nested(BTreeMap<String, FieldErrors>),
}

impl Default for FieldErrors {
    fn default() -> Self {
        FieldErrors::Nested(BTreeMap::new())
    }
}

impl FieldErrors {
    /// No error.
    pub fn new() -> FieldErrors {
        FieldErrors::default()
    }

    /// Adds `message` at `path` (a field, then keys): the messages there
    /// become a list, what was there before a key's list.
    pub fn add_at(&mut self, path: &[String], message: impl Into<Message>) {
        let message = message.into();
        let Some((last, keys)) = path.split_last() else {
            return;
        };
        let mut here = self;
        for key in keys {
            here = here.entry(key);
        }
        match here.entry(last) {
            FieldErrors::List(messages) => messages.push(message),
            nested => *nested = FieldErrors::List(vec![message]),
        }
    }

    /// Adds `message` to `field`'s.
    pub fn add(&mut self, field: &str, message: impl Into<Message>) {
        self.add_at(&[field.to_owned()], message);
    }

    /// The errors at `key`, made a map of keys first if they were not.
    fn entry(&mut self, key: &str) -> &mut FieldErrors {
        if let FieldErrors::List(_) = self {
            *self = FieldErrors::default();
        }
        match self {
            FieldErrors::Nested(map) => map
                .entry(key.to_owned())
                .or_insert_with(|| FieldErrors::Nested(BTreeMap::new())),
            FieldErrors::List(_) => self,
        }
    }

    /// Whether `field` has an error.
    pub(crate) fn has(&self, field: &str) -> bool {
        matches!(self, FieldErrors::Nested(map) if map.contains_key(field))
    }

    /// Every message with its field's path, keys joined by `.`
    /// (`("lines.0.count", "Enter a number.")`), in the fields' order: what
    /// a page shows beside each field, or in one sentence. In English: see
    /// [`FieldErrors::flat_in`].
    pub fn flat(&self) -> Vec<(String, String)> {
        self.flat_in(&crate::messages::English)
    }

    /// The same, each message in the language `lang` says.
    pub fn flat_in(&self, lang: &dyn zeste_query::translate::HasLanguage) -> Vec<(String, String)> {
        let mut out = Vec::new();
        self.flatten("", lang, &mut out);
        out
    }

    /// The errors as a JSON value, each message in the language `lang`
    /// says: what the answer's body is.
    pub fn to_json_in(&self, lang: &dyn zeste_query::translate::HasLanguage) -> serde_json::Value {
        match self {
            FieldErrors::List(messages) => {
                messages.iter().map(|m| m.text(lang).into_owned()).collect()
            }
            FieldErrors::Nested(map) => map
                .iter()
                .map(|(key, errors)| (key.clone(), errors.to_json_in(lang)))
                .collect::<serde_json::Map<_, _>>()
                .into(),
        }
    }

    fn flatten(
        &self,
        at: &str,
        lang: &dyn zeste_query::translate::HasLanguage,
        out: &mut Vec<(String, String)>,
    ) {
        match self {
            FieldErrors::List(messages) => {
                let texts = messages
                    .iter()
                    .map(|m| (at.to_owned(), m.text(lang).into_owned()));
                out.extend(texts);
            }
            FieldErrors::Nested(map) => {
                for (key, errors) in map {
                    let path = match at.is_empty() {
                        true => key.clone(),
                        false => format!("{at}.{key}"),
                    };
                    errors.flatten(&path, lang, out);
                }
            }
        }
    }

    /// The errors at `key`, if any.
    pub fn get(&self, key: &str) -> Option<&FieldErrors> {
        match self {
            FieldErrors::Nested(map) => map.get(key),
            FieldErrors::List(_) => None,
        }
    }

    /// The messages here: a field's list (none for nested errors).
    pub fn messages(&self) -> &[Message] {
        match self {
            FieldErrors::List(messages) => messages,
            FieldErrors::Nested(_) => &[],
        }
    }

    /// The keys that have errors, in order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        let map = match self {
            FieldErrors::Nested(map) => Some(map),
            FieldErrors::List(_) => None,
        };
        map.into_iter()
            .flat_map(|map| map.keys().map(String::as_str))
    }

    /// Has `key` errors?
    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// The errors by key (a list of messages alone is the whole's,
    /// `non_field_errors`, as DRF names it).
    pub fn into_map(self) -> BTreeMap<String, FieldErrors> {
        match self {
            FieldErrors::Nested(map) => map,
            FieldErrors::List(messages) => {
                BTreeMap::from([("non_field_errors".to_owned(), FieldErrors::List(messages))])
            }
        }
    }

    /// No error at all.
    pub fn is_empty(&self) -> bool {
        match self {
            FieldErrors::Nested(map) => map.is_empty(),
            FieldErrors::List(messages) => messages.is_empty(),
        }
    }

    /// The errors of `other` added to these, key by key.
    pub fn extend(&mut self, other: FieldErrors) {
        match (self, other) {
            (FieldErrors::List(mine), FieldErrors::List(theirs)) => mine.extend(theirs),
            (here, FieldErrors::List(theirs)) => {
                if here.is_empty() {
                    *here = FieldErrors::List(theirs);
                }
            }
            (here, FieldErrors::Nested(map)) => {
                for (key, errors) in map {
                    here.insert(key, errors);
                }
            }
        }
    }

    /// `errors` at `key`, after those there.
    pub fn insert(&mut self, key: impl Into<String>, errors: FieldErrors) {
        let here = self.entry(&key.into());
        match here.is_empty() {
            true => *here = errors,
            false => here.extend(errors),
        }
    }
}

/// Each field's messages, flat: what errors outside JSON fields are.
impl From<BTreeMap<String, Vec<String>>> for FieldErrors {
    fn from(flat: BTreeMap<String, Vec<String>>) -> FieldErrors {
        let map = flat
            .into_iter()
            .map(|(field, messages)| (field, FieldErrors::from(messages)))
            .collect();
        FieldErrors::Nested(map)
    }
}

/// Each field's messages.
impl From<BTreeMap<String, Vec<Message>>> for FieldErrors {
    fn from(flat: BTreeMap<String, Vec<Message>>) -> FieldErrors {
        let map = flat
            .into_iter()
            .map(|(field, messages)| (field, FieldErrors::List(messages)))
            .collect();
        FieldErrors::Nested(map)
    }
}

/// Errors by key.
impl From<BTreeMap<String, FieldErrors>> for FieldErrors {
    fn from(map: BTreeMap<String, FieldErrors>) -> FieldErrors {
        FieldErrors::Nested(map)
    }
}

/// One field's messages, as text.
impl From<Vec<String>> for FieldErrors {
    fn from(messages: Vec<String>) -> FieldErrors {
        FieldErrors::List(messages.into_iter().map(Message::from).collect())
    }
}

/// One field's messages.
impl From<Vec<Message>> for FieldErrors {
    fn from(messages: Vec<Message>) -> FieldErrors {
        FieldErrors::List(messages)
    }
}

#[cfg(test)]
mod tests {
    use super::FieldErrors;
    use serde_json::json;

    #[test]
    fn errors_nest_by_key_and_list_by_field() {
        let mut errors = FieldErrors::new();
        errors.add("name", "This field is required.");
        let path = ["stats".to_owned(), "storages".to_owned(), "1".to_owned()];
        errors.add_at(&path, "A valid integer is required.");
        assert_eq!(
            serde_json::to_value(&errors).unwrap(),
            json!({
                "name": ["This field is required."],
                "stats": {"storages": {"1": ["A valid integer is required."]}},
            })
        );
        assert_eq!(
            errors.get("name").unwrap().messages(),
            ["This field is required."]
        );
        assert_eq!(errors.keys().collect::<Vec<_>>(), ["name", "stats"]);
    }
}
