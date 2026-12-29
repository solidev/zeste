//! [`Answer`]: what a call answers, its body whole or
//! [streamed](Answer::streamed).

use serde_json::Value;
use zeste_query::translate::HasLanguage;

use super::{Bytes, Stream};
use crate::error::ApiError;

/// What a call answers.
#[derive(Debug, Clone)]
pub struct Answer {
    /// The HTTP status.
    pub status: u16,
    /// Names in lower case.
    pub headers: Vec<(String, String)>,
    /// The body's bytes; empty when the body is [`stream`](Answer::stream).
    pub body: Vec<u8>,
    /// A body sent as it is made, instead of `body`: an export of many
    /// rows, a file, events ([`Answer::streamed`]). The hooks that need the
    /// whole body (a cache, an `ETag`) leave such an answer alone.
    pub stream: Option<Stream>,
}

impl Answer {
    /// An answer of `status`, without headers or body.
    pub fn new(status: u16) -> Answer {
        Answer {
            status,
            headers: Vec::new(),
            body: Vec::new(),
            stream: None,
        }
    }

    /// An answer whose body is sent as `pieces` come, chunked: it is never
    /// held whole. An error from `pieces` ends the body there (the client
    /// sees it cut short, the log says why).
    pub fn streamed(
        status: u16,
        content_type: &str,
        pieces: impl futures_core::Stream<Item = Result<Bytes, std::io::Error>> + Send + 'static,
    ) -> Answer {
        let mut answer = Answer::new(status);
        answer.set_header("content-type", content_type);
        answer.stream = Some(Stream::new(pieces));
        answer
    }

    /// Is its body [streamed](Answer::streamed)?
    pub fn is_streamed(&self) -> bool {
        self.stream.is_some()
    }

    /// JSON already written.
    pub fn json(status: u16, body: Vec<u8>) -> Answer {
        Answer {
            status,
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body,
            stream: None,
        }
    }

    /// `value` as JSON.
    pub fn value(status: u16, value: &Value) -> Answer {
        Answer::json(status, serde_json::to_vec(value).unwrap_or_default())
    }

    /// An error's answer: its status, its JSON body (DRF's), its headers
    /// (`Retry-After`, `Allow`).
    pub fn error(error: &ApiError) -> Answer {
        Answer::error_in(error, &crate::messages::English)
    }

    /// The same, its messages in the language `lang` says (the
    /// request's: a [`Ctx`](crate::Ctx)).
    pub fn error_in(error: &ApiError, lang: &dyn HasLanguage) -> Answer {
        let mut answer = Answer::value(error.status(), &error.body_in(lang));
        answer.headers.extend(error.headers());
        answer
    }

    /// The first value of a header (`name` in lower case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// Sets a header, replacing it if it is there.
    pub fn set_header(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        match self.headers.iter_mut().find(|(n, _)| n == name) {
            Some(header) => header.1 = value,
            None => self.headers.push((name.to_owned(), value)),
        }
    }

    /// Is its status a success (2xx)?
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}
