//! The actions of a resource, a view or an endpoint ([`Client::action`],
//! [`Client::endpoint`]): found by name in what serves the host, their
//! method and path the action's, the `{id}` and `{segment}`s filled by
//! [`ActionCall`] before it is sent.

use std::fmt;
use std::future::Future;
use std::marker::PhantomData;

use serde::Serialize;
use zeste_api::Resource;
use zeste_api::serve::Kind;
use zeste_api::view::{Host, View};
use zeste_query::{KeyFor, KeyOf};

use super::{ActionCall, ActionName, Client, RequestBuilder, Response, url_key};

impl Client {
    /// An action of a resource or a view, by its name: `"delay"` (checked
    /// when the call is made), or [`action!`](crate::action)`(Host,
    /// "delay")` (checked when the test compiles). Its method and path are
    /// the action's; `.on(key)` gives a detail action its object,
    /// `.segment(name, value)` a `{segment}` of its path.
    #[track_caller]
    pub fn action<H: Host>(&self, name: impl Into<ActionName<H>>) -> ActionCall<H> {
        let name = name.into().name;
        let (served, slash) = self.served_in_form::<H>();
        let Some(route) = served.actions().into_iter().find(|a| a.name == name) else {
            let names: Vec<&str> = served.actions().iter().map(|a| a.name).collect();
            panic!(
                "`{name}` is not an action of `{}` (it has {})",
                std::any::type_name::<H>(),
                match names.is_empty() {
                    true => "none".to_owned(),
                    false => names.join(", "),
                }
            );
        };
        let url = slash.apply(&route.url(served.kind(), served.path()));
        ActionCall {
            client: self.clone(),
            method: route.method.upper(),
            url,
            object: served.kind() == Kind::Resource && route.detail,
            key: None,
            segments: Vec::new(),
            _host: PhantomData,
        }
    }

    /// The action of an endpoint (`#[endpoint]`): `client.endpoint(departed)`.
    #[track_caller]
    pub fn endpoint<E: View>(&self, _endpoint: E) -> ActionCall<E> {
        let served = self.served::<E>();
        let name = served
            .actions()
            .first()
            .map(|a| a.name)
            .unwrap_or_else(|| panic!("`{}` has no action", std::any::type_name::<E>()));
        self.action::<E>(ActionName::new(name))
    }
}

impl<H> ActionName<H> {
    #[doc(hidden)]
    pub const fn new(name: &'static str) -> ActionName<H> {
        ActionName {
            name,
            _host: PhantomData,
        }
    }
}

impl<H> From<&'static str> for ActionName<H> {
    fn from(name: &'static str) -> Self {
        ActionName::new(name)
    }
}

impl<H: Resource> ActionCall<H> {
    /// The object of a detail action: `.on(journey.id)`.
    pub fn on(mut self, key: impl KeyFor<KeyOf<H::Model>>) -> Self {
        self.key = Some(url_key::<H::Model>(key));
        self
    }
}

impl<H> ActionCall<H> {
    /// A `{name}` segment of the action's path.
    pub fn segment(mut self, name: &str, value: impl fmt::Display) -> Self {
        self.segments.push((name.to_owned(), value.to_string()));
        self
    }

    /// The request, its URL filled: to give it a body, parameters, a user.
    #[track_caller]
    pub fn request(self) -> RequestBuilder {
        let mut url = self.url;
        if self.object {
            let key = self
                .key
                .unwrap_or_else(|| panic!("the action at {url} is a detail one: `.on(key)`"));
            url = url.replacen("{id}", &key, 1);
        }
        for (name, value) in &self.segments {
            url = url.replace(&format!("{{{name}}}"), value);
        }
        if let Some(start) = url.find('{') {
            panic!(
                "the action at {url} needs the segment `{}`: `.segment(name, value)`",
                url[start + 1..].split('}').next().unwrap_or("")
            );
        }
        self.client.request(self.method, &url)
    }

    /// With a JSON body.
    #[track_caller]
    pub fn json(self, body: &impl Serialize) -> RequestBuilder {
        self.request().json(body)
    }

    /// Sent.
    #[track_caller]
    pub fn send(self) -> impl Future<Output = Response> + Send + 'static {
        self.request().send()
    }
}
