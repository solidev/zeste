//! What a typed call gives: [`Typed`] (awaited, the answer read as its
//! output), [`TypedList`] (a [`Page`] of them), and the page itself, which
//! asks for the pages beside it in the list's mode.

use std::fmt;
use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::pin::Pin;

use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{RequestBuilder, Response, TypedList, read};

/// A typed call ([`Client::retrieve`](super::Client::retrieve), [`Client::create`](super::Client::create)…): awaited, the
/// answer read as `T` once its status is the expected one; [`Typed::send`]
/// gives the answer as it is.
#[must_use = "a request does nothing until it is awaited"]
pub struct Typed<T> {
    request: RequestBuilder,
    expected: u16,
    _out: PhantomData<fn() -> T>,
}

impl<T: DeserializeOwned + Send + 'static> Typed<T> {
    /// A typed call of `request`, its answer expected with the status
    /// `expected`.
    pub(super) fn new(request: RequestBuilder, expected: u16) -> Typed<T> {
        Typed {
            request,
            expected,
            _out: PhantomData,
        }
    }

    /// Changes the request (`fields`, `include`, a user, a header).
    pub fn with(mut self, f: impl FnOnce(RequestBuilder) -> RequestBuilder) -> Self {
        self.request = f(self.request);
        self
    }

    /// `fields=…`: those fields (and the mandatory ones).
    pub fn fields(self, fields: &str) -> Self {
        self.with(|r| r.param("fields", fields))
    }

    /// `include=…`: fields sent on request.
    pub fn include(self, fields: &str) -> Self {
        self.with(|r| r.param("include", fields))
    }

    /// A query parameter.
    pub fn param(self, name: &str, value: impl fmt::Display) -> Self {
        self.with(|r| r.param(name, value))
    }

    /// As `user`.
    pub fn as_user(self, user: &crate::testing::User) -> Self {
        self.with(|r| r.as_user(user))
    }

    /// Its answer not checked against the OpenAPI document.
    pub fn unchecked(self) -> Self {
        self.with(RequestBuilder::unchecked)
    }

    /// The answer, whatever its status.
    #[track_caller]
    pub fn send(self) -> impl Future<Output = Response> + Send + 'static {
        self.request.send()
    }
}

impl<T: DeserializeOwned + Send + 'static> IntoFuture for Typed<T> {
    type Output = T;
    type IntoFuture = Pin<Box<dyn Future<Output = T> + Send>>;

    #[track_caller]
    fn into_future(self) -> Self::IntoFuture {
        let caller = std::panic::Location::caller();
        let expected = self.expected;
        let sent = self.request.send();
        Box::pin(async move {
            let answer = sent.await;
            assert!(
                answer.status == expected,
                "{} {} answered {}, not {expected} ({caller}): {}",
                answer.method,
                answer.path,
                answer.status,
                answer.text_shortened()
            );
            answer.json_as::<T>()
        })
    }
}

impl<T: DeserializeOwned + Send + 'static> TypedList<T> {
    /// A filter of the list, by its parameter's name (`city`,
    /// `city__in`): one its filter set does not have fails the test.
    #[track_caller]
    pub fn filter(mut self, name: &str, value: impl fmt::Display) -> Self {
        // A filter set written by hand may not list its names.
        assert!(
            self.filters.is_empty() || self.filters.contains(&name),
            "`{name}` is not a filter of `{}` (it has {})",
            self.resource,
            self.filters.join(", ")
        );
        self.typed = self.typed.param(name, value);
        self
    }

    /// Changes the request (`ordering`, `page_size`, a user).
    pub fn with(mut self, f: impl FnOnce(RequestBuilder) -> RequestBuilder) -> Self {
        self.typed = self.typed.with(f);
        self
    }

    /// `fields=…`: those fields (and the mandatory ones).
    pub fn fields(self, fields: &str) -> Self {
        self.with(|r| r.param("fields", fields))
    }

    /// `include=…`: fields sent on request.
    pub fn include(self, fields: &str) -> Self {
        self.with(|r| r.param("include", fields))
    }

    /// A query parameter (a filter is better given by [`TypedList::filter`],
    /// which checks its name).
    pub fn param(self, name: &str, value: impl fmt::Display) -> Self {
        self.with(|r| r.param(name, value))
    }

    /// As `user`.
    pub fn as_user(self, user: &crate::testing::User) -> Self {
        self.with(|r| r.as_user(user))
    }

    /// Its answer not checked against the OpenAPI document.
    pub fn unchecked(self) -> Self {
        self.with(RequestBuilder::unchecked)
    }

    /// The answer, whatever its status (not read as a page).
    #[track_caller]
    pub fn send(self) -> impl Future<Output = Response> + Send + 'static {
        self.typed.send()
    }
}

impl<T: DeserializeOwned + Send + 'static> IntoFuture for TypedList<T> {
    type Output = Page<T>;
    type IntoFuture = Pin<Box<dyn Future<Output = Page<T>> + Send>>;

    #[track_caller]
    fn into_future(self) -> Self::IntoFuture {
        let Typed {
            request, expected, ..
        } = self.typed;
        let follow = Follow {
            request: request.clone(),
            expected,
            filters: self.filters,
            resource: self.resource,
        };
        let page = Typed::<Page<T>>::new(request, expected).into_future();
        Box::pin(async move {
            let mut page = page.await;
            page.follow = Some(follow);
            page
        })
    }
}

/// What a page keeps of its request, to ask for the pages beside it.
#[derive(Clone)]
struct Follow {
    request: RequestBuilder,
    expected: u16,
    filters: &'static [&'static str],
    resource: &'static str,
}

/// A list's answer: its rows read as `T`, and what the pagination says
/// beside them (`count`, `next`, `nav`…). A list not paginated is its
/// rows alone.
///
/// [`Page::next`] and [`Page::prev`] ask for the pages beside it, in the
/// list's mode: the page number, the offset or the cursor its `nav` gives.
#[derive(Clone)]
pub struct Page<T> {
    /// The rows, read as `T`: each key of a row read (see
    /// [`Response::json_as`]).
    pub results: Vec<T>,
    /// The answer's other keys.
    pub meta: serde_json::Map<String, Value>,
    /// Its request, when [`Client::list`] asked for it.
    follow: Option<Follow>,
}

impl<T: fmt::Debug> fmt::Debug for Page<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Page")
            .field("results", &self.results)
            .field("meta", &self.meta)
            .finish()
    }
}

impl<T> Page<T> {
    /// How many rows the list has, all pages together, when the answer
    /// says it (`count`, or `nav.count`).
    pub fn count(&self) -> Option<u64> {
        self.meta
            .get("count")
            .or_else(|| self.meta.get("nav").and_then(|nav| nav.get("count")))
            .and_then(Value::as_u64)
    }

    /// How many rows this page has.
    pub fn len(&self) -> usize {
        self.results.len()
    }

    /// Whether this page has no row.
    pub fn is_empty(&self) -> bool {
        self.results.is_empty()
    }

    /// The page's `nav`: where it sits, in its mode's words.
    pub fn nav(&self) -> &Value {
        self.meta.get("nav").unwrap_or(&Value::Null)
    }
}

impl<T: DeserializeOwned + Send + 'static> Page<T> {
    /// The request of the next page (`.await` it), the same filters and
    /// parameters; `None` on the last.
    #[track_caller]
    pub fn next(&self) -> Option<TypedList<T>> {
        self.beside("next")
    }

    /// The request of the previous page; `None` on the first.
    #[track_caller]
    pub fn prev(&self) -> Option<TypedList<T>> {
        self.beside("prev")
    }

    /// The page `which` (`next`, `prev`) its `nav` points to: the same
    /// request, the parameter of the list's mode replaced.
    #[track_caller]
    fn beside(&self, which: &str) -> Option<TypedList<T>> {
        let follow = self.follow.as_ref().unwrap_or_else(|| {
            panic!("this page was not read by `Client::list`: it cannot follow `{which}`")
        });
        let value = self.nav().get(which).filter(|v| !v.is_null())?;
        let parameters = self.meta.get("parameters").and_then(Value::as_object);
        // The parameter `next` goes to: the cursor, the offset or the page.
        let name = ["cursor", "offset", "page"]
            .iter()
            .find_map(|key| parameters.and_then(|p| p.get(*key)).and_then(Value::as_str))
            .unwrap_or("page");
        let value = match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        Some(TypedList {
            typed: Typed::new(
                follow.request.clone().param_replaced(name, value),
                follow.expected,
            ),
            filters: follow.filters,
            resource: follow.resource,
        })
    }
}

impl<'de, T: DeserializeOwned> serde::Deserialize<'de> for Page<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;
        let value = Value::deserialize(deserializer)?;
        let (rows, meta) = match value {
            Value::Array(rows) => (rows, serde_json::Map::new()),
            Value::Object(mut map) => match map.remove("results") {
                Some(Value::Array(rows)) => (rows, map),
                _ => return Err(D::Error::custom("a page has no `results`")),
            },
            other => return Err(D::Error::custom(format!("not a page: {other}"))),
        };
        let results = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                read::<T>(row).map_err(|e| D::Error::custom(format!("results[{i}]: {e}")))
            })
            .collect::<Result<_, _>>()?;
        Ok(Page {
            results,
            meta,
            follow: None,
        })
    }
}
