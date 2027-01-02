//! A stored file, as a column holds it: its key in a storage.
//!
//! The column is a `varchar` (what Django's `FileField` is), the value a
//! key (`ab/cdef…/plan.pdf`), empty when there is no file. In an answer it
//! is an object, `{"url": …, "name": …, "size": …}`, or `null` without a
//! file: the URL and the size come from the storage the application has,
//! which the serialization is given ([`describing`]). Without one, they
//! are `null`.

use std::cell::RefCell;
use std::sync::Arc;

use bytes::BytesMut;
use serde::{Deserialize, Serialize, Serializer};
use tokio_postgres::types::{FromSql, IsNull, ToSql, Type, to_sql_checked};
use zeste_query::{ToValue, Value};

type Boxed = Box<dyn std::error::Error + Sync + Send>;

/// The key of a stored file.
///
/// Read back from an answer (a test's typed call), it is what the answer
/// told of it, [`File::described`]: the key is not sent, so it is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct File(pub String, Option<Box<Described>>);

/// A file as an answer describes it: `{"url": …, "name": …, "size": …}`.
/// The URL and the size are `None` when the application has no storage
/// to tell them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Described {
    /// Where a client downloads it; `None` without a storage.
    pub url: Option<String>,
    /// The name it was uploaded under.
    pub name: String,
    /// Its size in bytes; `None` without a storage.
    pub size: Option<u64>,
}

impl File {
    /// The file stored under `key`, as the storage named it.
    pub fn new(key: impl Into<String>) -> File {
        File(key.into(), None)
    }

    /// What an answer told of the file, when it was read from one (an
    /// output's `Deserialize`); `None` for a key read from the database.
    pub fn described(&self) -> Option<&Described> {
        self.1.as_deref()
    }

    /// Its key in the storage (empty when it was read back from an answer).
    pub fn key(&self) -> &str {
        &self.0
    }

    /// No file: an empty key, as Django writes it.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty() && self.1.is_none()
    }

    /// The file's name: the key's last part (read back from an answer,
    /// the name it gave).
    pub fn name(&self) -> &str {
        match &self.1 {
            Some(described) if self.0.is_empty() => &described.name,
            _ => self.0.rsplit('/').next().unwrap_or(""),
        }
    }
}

/// What a storage tells of a file, for an answer.
pub trait Describe {
    /// Its URL and its size, when they are known without asking the
    /// storage again.
    fn describe(&self, key: &str) -> Option<(Option<String>, Option<u64>)>;
}

struct Context {
    describe: Arc<dyn Describe + Send + Sync>,
    missing: Vec<String>,
}

thread_local! {
    static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) };
}

/// Runs `serialize` (synchronous, on this thread) with `describe` telling
/// the files' URLs and sizes; returns its result and the keys it did not
/// know, for the caller to fetch and serialize again.
pub fn describing<T>(
    describe: Arc<dyn Describe + Send + Sync>,
    serialize: impl FnOnce() -> T,
) -> (T, Vec<String>) {
    // Taken out when `serialize` ends, also when it panics.
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            CONTEXT.with(|c| c.borrow_mut().take());
        }
    }
    CONTEXT.with(|c| {
        *c.borrow_mut() = Some(Context {
            describe,
            missing: Vec::new(),
        })
    });
    let guard = Guard;
    let out = serialize();
    let missing = CONTEXT.with(|c| {
        c.borrow_mut()
            .as_mut()
            .map(|c| std::mem::take(&mut c.missing))
    });
    drop(guard);
    (out, missing.unwrap_or_default())
}

impl Serialize for File {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;

        if self.is_empty() {
            return serializer.serialize_none();
        }
        if let (true, Some(described)) = (self.0.is_empty(), &self.1) {
            return described.serialize(serializer);
        }
        let described = CONTEXT.with(|c| {
            let mut context = c.borrow_mut();
            let context = context.as_mut()?;
            let described = context.describe.describe(&self.0);
            if described.as_ref().is_none_or(|(_, size)| size.is_none()) {
                context.missing.push(self.0.clone());
            }
            described
        });
        let (url, size) = described.unwrap_or((None, None));
        let mut map = serializer.serialize_map(Some(3))?;
        map.serialize_entry("url", &url)?;
        map.serialize_entry("name", self.name())?;
        map.serialize_entry("size", &size)?;
        map.end()
    }
}

/// A key (`"ab/cd…/plan.pdf"`, what a JSON column or a body holds), or
/// the object an answer describes the file with (read back by a test).
impl<'de> Deserialize<'de> for File {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<File, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Sent {
            Key(String),
            Described(Described),
        }
        Ok(match Sent::deserialize(deserializer)? {
            Sent::Key(key) => File::new(key),
            Sent::Described(described) => File(String::new(), Some(Box::new(described))),
        })
    }
}

/// A bulk write sends an array of files as their keys' text.
impl zeste_query::ArrayText for File {}

impl zeste_query::text_search::SearchedText for File {}

impl ToValue for File {
    fn to_value(self) -> Value {
        Value::Text(self.0)
    }
}

impl<'a> FromSql<'a> for File {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, Boxed> {
        Ok(File::new(String::from_sql(ty, raw)?))
    }

    fn accepts(ty: &Type) -> bool {
        <String as FromSql>::accepts(ty)
    }
}

impl ToSql for File {
    fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, Boxed> {
        self.0.to_sql(ty, out)
    }

    fn accepts(ty: &Type) -> bool {
        <String as ToSql>::accepts(ty)
    }

    to_sql_checked!();
}

#[cfg(test)]
mod tests {
    use super::{Described, File};

    #[test]
    fn a_file_reads_back_from_a_key_or_an_answer() {
        let key: File = serde_json::from_value(serde_json::json!("ab/plan.pdf")).unwrap();
        assert_eq!((key.key(), key.described()), ("ab/plan.pdf", None));
        let answer: File = serde_json::from_value(
            serde_json::json!({"url": "/media/ab/plan.pdf", "name": "plan.pdf", "size": 3}),
        )
        .unwrap();
        assert_eq!((answer.key(), answer.name()), ("", "plan.pdf"));
        assert_eq!(
            answer.described(),
            Some(&Described {
                url: Some("/media/ab/plan.pdf".into()),
                name: "plan.pdf".into(),
                size: Some(3)
            })
        );
    }
}
