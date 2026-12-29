//! The tests' client: requests served by zeste's own dispatch, in process.
//!
//! [`Client`] holds who it is and what every request carries; here, how it
//! is made and its verbs. The rest, by what a test asks of it:
//!
//! - `request.rs`: [`RequestBuilder`], a request being written, and its
//!   sending (the dispatcher, then the OpenAPI check);
//! - `multipart.rs`: [`Multipart`], a form with files, as a body;
//! - `response.rs`: what [`Response`] tells of an answer;
//! - `sign_in.rs`: signing in and out through `zeste_auth`'s routes;
//! - `calls.rs`: the typed calls ([`Client::retrieve`], [`Client::list`]…);
//! - `typed.rs`: what they give, [`Typed`], [`TypedList`] and [`Page`];
//! - `action.rs`: the actions of a resource, a view or an endpoint;
//! - `nested.rs`: the calls of a nested form (feature `nested-routes`).
//!
//! The types whose fields several of them read ([`Response`],
//! [`ActionName`], [`ActionCall`], [`TypedList`]) are written here.

mod action;
mod calls;
mod multipart;
#[cfg(feature = "nested-routes")]
mod nested;
mod request;
mod response;
mod sign_in;
mod typed;

pub use multipart::Multipart;
#[cfg(feature = "nested-routes")]
pub use nested::{NestedCalls, ParentKeys};
pub use request::RequestBuilder;
use response::read;
pub use typed::{Page, Typed};

use std::any::TypeId;
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use serde_json::Value;
use zeste_api::TrailingSlash;
use zeste_api::dispatch::Dispatcher;
use zeste_api::serve::Served;
use zeste_api::{ApiError, AppState, Application, Authenticate, BoxFuture, Identity};
use zeste_db::Db;
use zeste_query::{Key as _, KeyFor, KeyOf, Keyed, Model};

use super::openapi::Checker;

/// Requests to an application, served in process by zeste's own routing
/// and pipeline (no socket, no web framework): DRF's `APIClient`.
///
/// ```ignore
/// # // from: examples/api/tests/api.rs#client
/// let client = t.client().as_user(&alice);
/// let answer = client
///     .post("/reservations")
///     .json(&json!({ "journey": 1, "seat": 3 }))
///     .await;
/// answer.assert_status(201);
/// assert_eq!(answer.json()["status"], "booked");
/// ```
///
/// Each answer is checked against the application's OpenAPI document (the
/// whole one): the schema of its operation and status. A mistake there
/// fails the test; [`Client::unchecked`] or [`RequestBuilder::unchecked`]
/// skips it.
///
/// Cheap to clone; the methods that change who it is (`as_user`, `token`)
/// give another client.
#[derive(Clone)]
pub struct Client {
    app: Application,
    state: AppState,
    dispatcher: Dispatcher,
    auth: Auth,
    /// The refresh token of a sign-in ([`Client::sign_in`]), which
    /// [`Client::logout`] sends.
    refresh: Option<String>,
    headers: Vec<(String, String)>,
    check: bool,
    checker: Arc<Checker>,
}

#[derive(Clone)]
enum Auth {
    Anonymous,
    Token(String),
    Identity(Identity),
}

/// The application's `Authenticate` bypassed: every request is `identity`.
struct As(Identity);

impl Authenticate for As {
    fn authenticate<'a>(
        &'a self,
        _: &'a Db,
        _: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<Identity>, ApiError>> {
        Box::pin(async move { Ok(Some(self.0.clone())) })
    }
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let who = match &self.auth {
            Auth::Anonymous => "anonymous".to_owned(),
            Auth::Token(_) => "a token".to_owned(),
            Auth::Identity(identity) => format!("user {}", identity.id),
        };
        write!(f, "Client({}, {who})", self.app.title())
    }
}

impl Client {
    /// A client of `app` on `db` (its state built as a server builds it).
    pub fn new(app: &Application, db: &Db) -> Client {
        Client::with_state(app, app.state(db.clone()))
    }

    /// A client of `app` with a state of its own (several databases,
    /// services changed).
    pub fn with_state(app: &Application, state: AppState) -> Client {
        Client {
            app: app.clone(),
            state,
            dispatcher: app.dispatcher(),
            auth: Auth::Anonymous,
            refresh: None,
            headers: Vec::new(),
            check: true,
            checker: Arc::new(Checker::default()),
        }
    }

    /// The same client, its answers held to `checker`'s validators: a
    /// test's, made once and shared by its clients ([`Test::client`](super::Test::client)).
    pub(crate) fn with_checker(mut self, checker: Arc<Checker>) -> Client {
        self.checker = checker;
        self
    }

    /// The state requests are served with.
    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// The application.
    pub fn app(&self) -> &Application {
        &self.app
    }

    /// Every request as `user` (a test's user, `t.user(..)`), without a
    /// token: DRF's `force_authenticate`. The application's
    /// `Authenticate` is not called.
    pub fn as_user(&self, user: &super::User) -> Client {
        self.as_identity(user.identity.clone())
    }

    /// Every request as `identity`, the application's `Authenticate`
    /// bypassed: for an application without `zeste_auth`, or a user who
    /// is not in the database.
    pub fn as_identity(&self, identity: Identity) -> Client {
        Client {
            auth: Auth::Identity(identity),
            ..self.clone()
        }
    }

    /// Every request anonymous.
    pub fn anonymous(&self) -> Client {
        Client {
            auth: Auth::Anonymous,
            ..self.clone()
        }
    }

    /// Every request with `Authorization: Bearer <token>`, read by the
    /// application's `Authenticate` as a server's request is.
    pub fn token(&self, token: &str) -> Client {
        Client {
            auth: Auth::Token(token.to_owned()),
            ..self.clone()
        }
    }

    /// A header on every request.
    pub fn header(&self, name: &str, value: &str) -> Client {
        let mut client = self.clone();
        client
            .headers
            .push((name.to_ascii_lowercase(), value.to_owned()));
        client
    }

    /// Its answers not checked against the OpenAPI document.
    pub fn unchecked(&self) -> Client {
        Client {
            check: false,
            ..self.clone()
        }
    }

    /// A `GET` of `path` (a query may follow it: `/stations?city=Brest`).
    pub fn get(&self, path: &str) -> RequestBuilder {
        self.request("GET", path)
    }

    /// A `HEAD` of `path`: the `GET`'s status and headers, no body (as a
    /// server sends it).
    pub fn head(&self, path: &str) -> RequestBuilder {
        self.request("HEAD", path)
    }

    /// A `POST` of `path`; its body is given by the [`RequestBuilder`]
    /// (`.json(..)`, `.multipart(..)`).
    pub fn post(&self, path: &str) -> RequestBuilder {
        self.request("POST", path)
    }

    /// A `PUT` of `path`.
    pub fn put(&self, path: &str) -> RequestBuilder {
        self.request("PUT", path)
    }

    /// A `PATCH` of `path`.
    pub fn patch(&self, path: &str) -> RequestBuilder {
        self.request("PATCH", path)
    }

    /// A `DELETE` of `path`.
    pub fn delete(&self, path: &str) -> RequestBuilder {
        self.request("DELETE", path)
    }

    /// What serves `T` in the application: its path, its kind, its routes.
    #[track_caller]
    fn served<T: 'static>(&self) -> Arc<dyn Served> {
        self.served_in_form::<T>().0
    }

    /// The same, and the trailing slash of its paths.
    #[track_caller]
    fn served_in_form<T: 'static>(&self) -> (Arc<dyn Served>, TrailingSlash) {
        self.app
            .mounted_in_form()
            .find(|(mounted, _)| {
                !mounted.is_nested() && mounted.served.type_id() == TypeId::of::<T>()
            })
            .map(|(mounted, slash)| (mounted.served.clone(), slash))
            .unwrap_or_else(|| {
                panic!(
                    "`{}` is not mounted in the application `{}`",
                    std::any::type_name::<T>(),
                    self.app.title()
                )
            })
    }
}

/// A key as a URL has it: with its model's prefix (`stor_10`).
fn url_key<M: Keyed>(key: impl KeyFor<KeyOf<M>>) -> String {
    let raw = match key.into_key().to_json() {
        Value::String(text) => text,
        other => other.to_string(),
    };
    match <M as Model>::PREFIX {
        Some(prefix) => format!("{prefix}_{raw}"),
        None => raw,
    }
}

/// The name of an action of `H`: from a `&'static str` (checked when the
/// call is made), or [`action!`](crate::action) (checked when the test
/// compiles).
pub struct ActionName<H> {
    name: &'static str,
    _host: PhantomData<fn() -> H>,
}

/// An action's call, before it is sent.
pub struct ActionCall<H> {
    client: Client,
    method: &'static str,
    url: String,
    object: bool,
    key: Option<String>,
    segments: Vec<(String, String)>,
    _host: PhantomData<fn() -> H>,
}

/// An answer.
#[derive(Debug, Clone)]
pub struct Response {
    method: String,
    path: String,
    status: u16,
    headers: Vec<(String, String)>,
    /// The whole body: a streamed one's pieces put together.
    body: Vec<u8>,
    /// A streamed body's pieces, as they came (`None`: not streamed).
    pieces: Option<Vec<Vec<u8>>>,
    /// The error that cut a streamed body short.
    cut: Option<String>,
}

/// [`Client::list`]: a typed call whose answer is a [`Page`].
#[must_use = "a request does nothing until it is awaited"]
pub struct TypedList<T> {
    typed: Typed<T>,
    filters: &'static [&'static str],
    resource: &'static str,
}
