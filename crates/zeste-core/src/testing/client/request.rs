//! A request being written ([`RequestBuilder`], from [`Client::request`]
//! and the verbs) and sent: served by the application's dispatcher, in
//! process, its answer held to the OpenAPI document (`openapi.rs`) unless
//! `unchecked`.

use std::fmt;
use std::future::{Future, IntoFuture};
use std::pin::Pin;
use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
use zeste_api::{AppState, Identity, Request};

use super::{As, Auth, Client, Multipart, Response};

/// A streamed answer read whole, as a client would: its pieces, put
/// together in its `body`, and the error that cut it short.
async fn read_stream(answer: &mut crate::api::Answer) -> (Option<Vec<Vec<u8>>>, Option<String>) {
    let Some(stream) = answer.stream.take() else {
        return (None, None);
    };
    let read = stream.read().await;
    let pieces: Vec<Vec<u8>> = read.pieces.iter().map(|piece| piece.to_vec()).collect();
    answer.body = pieces.concat();
    (Some(pieces), read.error.map(|error| error.to_string()))
}

impl Client {
    /// A request of any method.
    pub fn request(&self, method: &str, path: &str) -> RequestBuilder {
        let (path, query) = match path.split_once('?') {
            Some((path, query)) => (path.to_owned(), query.to_owned()),
            None => (path.to_owned(), String::new()),
        };
        RequestBuilder {
            client: self.clone(),
            method: method.to_ascii_uppercase(),
            path,
            query,
            headers: self.headers.clone(),
            body: Vec::new(),
            peer: None,
            check: self.check,
        }
    }
}

/// A request being written: [`Client::get`] and the others.
#[must_use = "a request does nothing until it is sent: `.send().await`"]
#[derive(Clone)]
pub struct RequestBuilder {
    client: Client,
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    peer: Option<std::net::SocketAddr>,
    check: bool,
}

impl RequestBuilder {
    /// Query parameters, added to those of the path: `.query(&[("page_size", "2")])`.
    pub fn query(mut self, pairs: &[(&str, &str)]) -> Self {
        for (name, value) in pairs {
            self = self.param(name, value);
        }
        self
    }

    /// One query parameter, in place of those of that name the request
    /// has.
    pub fn param_replaced(mut self, name: &str, value: impl fmt::Display) -> Self {
        let encoded = encode(name);
        self.query = self
            .query
            .split('&')
            .filter(|pair| !pair.is_empty() && pair.split('=').next() != Some(encoded.as_str()))
            .collect::<Vec<_>>()
            .join("&");
        self.param(name, value)
    }

    /// One query parameter.
    pub fn param(mut self, name: &str, value: impl fmt::Display) -> Self {
        if !self.query.is_empty() {
            self.query.push('&');
        }
        self.query.push_str(&encode(name));
        self.query.push('=');
        self.query.push_str(&encode(&value.to_string()));
        self
    }

    /// The fields of a struct as query parameters (typed parameters: a
    /// `#[derive(Parameters)]` struct that is `Serialize`, or any): a
    /// list joined by commas, a `None` left out.
    #[track_caller]
    pub fn params(mut self, params: &impl Serialize) -> Self {
        let value = serde_json::to_value(params).unwrap_or_else(|e| panic!("parameters: {e}"));
        let Value::Object(map) = value else {
            panic!("parameters are a struct's fields, not {value}");
        };
        for (name, value) in map {
            let text = match value {
                Value::Null => continue,
                Value::String(text) => text,
                Value::Array(items) => items
                    .iter()
                    .map(|v| match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join(","),
                other => other.to_string(),
            };
            self = self.param(&name, text);
        }
        self
    }

    /// A JSON body.
    #[track_caller]
    pub fn json(mut self, body: &impl Serialize) -> Self {
        self.body = serde_json::to_vec(body).unwrap_or_else(|e| panic!("a JSON body: {e}"));
        self.header("content-type", "application/json")
    }

    /// A form with files (`multipart/form-data`).
    pub fn multipart(mut self, form: Multipart) -> Self {
        let (content_type, body) = form.finish();
        self.body = body;
        self.header("content-type", &content_type)
    }

    /// A raw body.
    pub fn body(mut self, content_type: &str, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self.header("content-type", content_type)
    }

    /// A header (its name in lower case), replacing one of that name.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        let name = name.to_ascii_lowercase();
        self.headers.retain(|(n, _)| *n != name);
        self.headers.push((name, value.to_owned()));
        self
    }

    /// The client's address, as a server would see it (a sign-in by
    /// address, the audit log's): `.peer("10.1.2.3:40000".parse()?)`.
    pub fn peer(mut self, peer: std::net::SocketAddr) -> Self {
        self.peer = Some(peer);
        self
    }

    /// This request with `Authorization: Bearer <token>`.
    pub fn token(mut self, token: &str) -> Self {
        self.client.auth = Auth::Token(token.to_owned());
        self
    }

    /// This request as `user`, without a token.
    pub fn as_user(mut self, user: &crate::testing::User) -> Self {
        self.client.auth = Auth::Identity(user.identity.clone());
        self
    }

    /// This request as `identity`.
    pub fn as_identity(mut self, identity: Identity) -> Self {
        self.client.auth = Auth::Identity(identity);
        self
    }

    /// This request anonymous.
    pub fn anonymous(mut self) -> Self {
        self.client.auth = Auth::Anonymous;
        self
    }

    /// Its answer not checked against the OpenAPI document.
    pub fn unchecked(mut self) -> Self {
        self.check = false;
        self
    }

    /// Sent; the answer, whatever its status. A panic of the application
    /// is a 500, as on a server.
    #[track_caller]
    pub fn send(self) -> impl Future<Output = Response> + Send + 'static {
        let caller = std::panic::Location::caller();
        async move {
            let mut this = self;
            let (state, request) = this.served_as();
            // The tables it writes: what its `touches(..)` must say.
            let served = async {
                let mut answer = this.client.dispatcher.dispatch(&state, request).await;
                let (pieces, cut) = read_stream(&mut answer).await;
                (answer, pieces, cut)
            };
            let ((answer, pieces, cut), wrote) = zeste_db::wrote(served).await;
            let response = Response {
                method: this.method,
                path: match this.query.is_empty() {
                    true => this.path,
                    false => format!("{}?{}", this.path, this.query),
                },
                status: answer.status,
                headers: answer.headers,
                body: answer.body,
                pieces,
                cut,
            };
            if this.check {
                this.client.hold_to_document(&response, &wrote, caller);
            }
            response
        }
    }

    /// The request as the dispatcher reads it, and the state it is served
    /// with: a token in its headers, or an identity in the state's
    /// `Authenticate`. Its headers and body are taken.
    fn served_as(&mut self) -> (AppState, Request) {
        let mut headers = std::mem::take(&mut self.headers);
        let mut state = self.client.state.clone();
        match &self.client.auth {
            Auth::Anonymous => {}
            Auth::Token(token) => {
                headers.retain(|(n, _)| n != "authorization");
                headers.push(("authorization".to_owned(), format!("Bearer {token}")));
            }
            Auth::Identity(identity) => state.auth = Arc::new(As(identity.clone())),
        }
        let request = Request {
            method: self.method.clone(),
            path: self.path.clone(),
            query: self.query.clone(),
            headers,
            body: std::mem::take(&mut self.body),
            peer: self.peer,
            ..Request::default()
        };
        (state, request)
    }
}

impl Client {
    /// Fails the test when `response` is not what the OpenAPI document
    /// says of its operation, or when it `wrote` a table its `touches(..)`
    /// does not name, with the place of the request (`caller`).
    fn hold_to_document(
        &self,
        response: &Response,
        wrote: &[&str],
        caller: &std::panic::Location<'_>,
    ) {
        let path = response.path.split('?').next().unwrap_or("");
        let mut template = self.dispatcher.template(&response.method, path);
        // A route of the application's own (`.axum(..)`): held to what
        // `describe(..)` says of it, if it says something.
        if template.is_none() && self.dispatcher.serves_own() {
            template = self.checker.described_path(&self.state, path);
        }
        if let Err(problems) = self
            .checker
            .check(&self.state, template.as_deref(), response, wrote)
        {
            panic!(
                "{} {} answered {} not as the OpenAPI document says ({caller}; \
                 `.unchecked()` skips the check):\n- {}\nthe answer: {}",
                response.method,
                response.path,
                response.status,
                problems.join("\n- "),
                response.text_shortened(),
            );
        }
    }
}

impl IntoFuture for RequestBuilder {
    type Output = Response;
    type IntoFuture = Pin<Box<dyn Future<Output = Response> + Send>>;

    /// `client.get("/stations").await`: the same as `.send().await`.
    #[track_caller]
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.send())
    }
}

/// Percent-encodes a query's name or value.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b',' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
