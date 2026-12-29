//! [`Multipart`]: a form with files, written as the `multipart/form-data`
//! body a browser sends ([`RequestBuilder::multipart`](super::RequestBuilder::multipart)).

use std::fmt;

/// A form with files, for [`RequestBuilder::multipart`](super::RequestBuilder::multipart).
#[derive(Debug, Clone, Default)]
pub struct Multipart {
    parts: Vec<Part>,
}

/// A field of a form: its name, its file's name and type, its bytes.
type Part = (String, Option<(String, String)>, Vec<u8>);

impl Multipart {
    /// An empty form.
    pub fn new() -> Multipart {
        Multipart::default()
    }

    /// A field.
    pub fn text(mut self, name: &str, value: impl fmt::Display) -> Multipart {
        self.parts
            .push((name.to_owned(), None, value.to_string().into_bytes()));
        self
    }

    /// A file: its name and its content type.
    pub fn file(
        mut self,
        name: &str,
        filename: &str,
        content_type: &str,
        bytes: impl Into<Vec<u8>>,
    ) -> Multipart {
        self.parts.push((
            name.to_owned(),
            Some((filename.to_owned(), content_type.to_owned())),
            bytes.into(),
        ));
        self
    }

    /// The form's content type (with its boundary) and its body, the
    /// parts in the order given.
    pub(super) fn finish(self) -> (String, Vec<u8>) {
        let boundary = "zeste-test-boundary-7MA4YWxkTrZu0gW";
        let mut body = Vec::new();
        for (name, file, bytes) in self.parts {
            body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
            match file {
                Some((filename, content_type)) => body.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\n\
                         Content-Type: {content_type}\r\n\r\n"
                    )
                    .as_bytes(),
                ),
                None => body.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
                ),
            }
            body.extend_from_slice(&bytes);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        (format!("multipart/form-data; boundary={boundary}"), body)
    }
}
