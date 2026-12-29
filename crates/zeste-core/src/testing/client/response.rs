//! What [`Response`] tells of an answer (status, headers, body, JSON),
//! and `read`, the strict reading of a body as a type: a key the type does
//! not read is an error.

use serde::de::DeserializeOwned;
use serde_json::Value;

use super::Response;

impl Response {
    /// The status code: `200`, `404`…
    pub fn status(&self) -> u16 {
        self.status
    }

    /// The request's method.
    pub fn method(&self) -> &str {
        &self.method
    }

    /// The request's path, with its query.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Every header, names in lower case.
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// The first value of a header.
    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.as_str())
    }

    /// The body, as sent.
    pub fn bytes(&self) -> &[u8] {
        &self.body
    }

    /// The body's pieces as they were sent: a streamed body's
    /// ([`Answer::streamed`](crate::api::Answer::streamed)), each as it
    /// came; any other body is one piece.
    pub fn chunks(&self) -> Vec<&[u8]> {
        match &self.pieces {
            Some(pieces) => pieces.iter().map(Vec::as_slice).collect(),
            None => vec![self.body.as_slice()],
        }
    }

    /// Was the body streamed?
    pub fn is_streamed(&self) -> bool {
        self.pieces.is_some()
    }

    /// The error that cut a streamed body short, as the server logged it;
    /// `None` when it was sent whole.
    pub fn cut_short(&self) -> Option<&str> {
        self.cut.as_deref()
    }

    /// The body as text (what is not UTF-8 replaced).
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// The body as a failure shows it: its first 2,000 characters, or
    /// `(empty)`.
    pub(super) fn text_shortened(&self) -> String {
        let text = self.text();
        match text.char_indices().nth(2000) {
            Some((at, _)) => format!("{}… ({} bytes)", &text[..at], text.len()),
            None if text.is_empty() => "(empty)".to_owned(),
            None => text,
        }
    }

    /// The body as JSON; `null` when it is empty. Fails the test when it
    /// is not JSON.
    #[track_caller]
    pub fn json(&self) -> Value {
        if self.body.is_empty() {
            return Value::Null;
        }
        serde_json::from_slice(&self.body).unwrap_or_else(|e| {
            panic!(
                "{} {} answered {} with what is not JSON ({e}): {}",
                self.method,
                self.path,
                self.status,
                self.text_shortened()
            )
        })
    }

    /// The body read as `T`: an output (`StationOut`), a struct of the
    /// test's. A key of the answer that `T` does not have fails the test,
    /// as a missing or mistyped one does.
    #[track_caller]
    pub fn json_as<T: DeserializeOwned>(&self) -> T {
        match read::<T>(&self.json()) {
            Ok(value) => value,
            Err(error) => panic!(
                "{} {} answered {}, not a `{}`: {error}\nthe answer: {}",
                self.method,
                self.path,
                self.status,
                std::any::type_name::<T>(),
                self.text_shortened()
            ),
        }
    }

    /// Fails the test, with the body, unless the status is `status`.
    #[track_caller]
    pub fn assert_status(&self, status: u16) -> &Response {
        assert!(
            self.status == status,
            "{} {} answered {}, not {status}: {}",
            self.method,
            self.path,
            self.status,
            self.text_shortened()
        );
        self
    }
}

/// `value` read as `T`, every key of it read: one that `T` ignores is an
/// error.
pub(crate) fn read<T: DeserializeOwned>(value: &Value) -> Result<T, String> {
    let mut ignored = Vec::new();
    let read = serde_ignored::deserialize(value, |path| ignored.push(path.to_string()))
        .map_err(|e: serde_json::Error| e.to_string())?;
    match ignored.is_empty() {
        true => Ok(read),
        false => Err(format!(
            "it does not read {}",
            ignored
                .iter()
                .map(|p| format!("`{p}`"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}
