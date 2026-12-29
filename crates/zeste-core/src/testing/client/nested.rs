//! The calls of a nested form ([`Client::nested`], feature
//! `nested-routes`): the form found among the mounted ones, its path filled
//! with the parents' keys ([`ParentKeys`], one per parent, written by
//! `parent_keys!` for tuples), then [`NestedCalls`], the typed calls under
//! it.

use std::any::TypeId;
use std::marker::PhantomData;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use zeste_api::serve::{Kind, Served};
use zeste_api::{Resource, TrailingSlash};
use zeste_query::{KeyFor, KeyOf};

use super::{ActionCall, ActionName, Client, RequestBuilder, Typed, TypedList, url_key};

impl Client {
    /// The calls of a nested form of `R` (`WagonResource::train`), under
    /// the parents `keys` (one key, or a tuple of keys for a form under
    /// another: `(region.id, station.id)`, the outermost first), typed as
    /// the form's parents' keys: another table's does not compile.
    ///
    /// ```ignore
    /// # // from: examples/api/tests/api.rs#nested
    /// let wagons = client.nested(WagonResource::train, train).list().await;
    /// let note = client
    ///     .nested(NoteResource::in_region_station, (region, station))
    ///     .create(&json!({ "text": "Closed on Sundays" }))
    ///     .await;
    /// ```
    ///
    /// Fails the test when the form is not mounted (nested routes off).
    #[track_caller]
    pub fn nested<R: Resource, K>(
        &self,
        form: zeste_api::nesting::Form<R, K>,
        keys: impl ParentKeys<K>,
    ) -> NestedCalls<R> {
        let found = self.app.mounted_in_form().find_map(|(mounted, slash)| {
            let info = mounted.served.nesting()?;
            (mounted.served.type_id() == TypeId::of::<R>() && info.name == form.name)
                .then(|| (mounted.served.clone(), info.clone(), slash))
        });
        let Some((served, info, slash)) = found else {
            panic!(
                "the nested form `{}` of `{}` is not mounted in the application `{}` (are \
                 nested routes off?)",
                form.name,
                std::any::type_name::<R>(),
                self.app.title()
            );
        };
        let keys = keys.texts();
        assert_eq!(
            keys.len(),
            info.parents.len(),
            "the nested form `{}` has {} parents",
            form.name,
            info.parents.len()
        );
        let mut path = info.path.to_owned();
        for (level, key) in info.parents.iter().zip(keys) {
            let key = match level.prefix {
                Some(prefix) => format!("{prefix}_{key}"),
                None => key,
            };
            path = path.replacen(&format!("{{{}}}", level.segment), &key, 1);
        }
        NestedCalls {
            client: self.clone(),
            served,
            path,
            slash,
            _resource: PhantomData,
        }
    }
}

/// The keys of a nested form's parents, as [`Client::nested`] takes
/// them: one key for a form under one parent, a tuple of keys for one
/// under several levels, each typed as its parent's key (or raw).
#[diagnostic::on_unimplemented(
    message = "these are not the keys of this form's parents: one key per parent, the \
               outermost first, each its parent's (typed or raw)",
    label = "the keys of the form's parents, the outermost first",
    note = "one key for a form under one parent, a tuple `(region, station)` for a form under \
            two levels; each its parent's typed key (`StationId`), or a raw one (`3`)"
)]
pub trait ParentKeys<K> {
    /// Each key as a URL has it, without its prefix.
    fn texts(self) -> Vec<String>;
}

fn key_text<K: zeste_query::Key>(key: K) -> String {
    match key.to_json() {
        Value::String(text) => text,
        other => other.to_string(),
    }
}

impl<A: KeyFor<KA>, KA: zeste_query::Key> ParentKeys<(KA,)> for A {
    fn texts(self) -> Vec<String> {
        vec![key_text(self.into_key())]
    }
}

macro_rules! parent_keys {
    ($(($($a:ident: $k:ident),*)),*) => {$(
        impl<$($a: KeyFor<$k>, $k: zeste_query::Key),*> ParentKeys<($($k,)*)> for ($($a,)*) {
            #[allow(non_snake_case)]
            fn texts(self) -> Vec<String> {
                let ($($a,)*) = self;
                vec![$(key_text($a.into_key())),*]
            }
        }
    )*};
}

parent_keys!(
    (A: KA, B: KB),
    (A: KA, B: KB, C: KC),
    (A: KA, B: KB, C: KC, D: KD),
    (A: KA, B: KB, C: KC, D: KD, E: KE)
);

/// The typed calls of a nested form ([`Client::nested`]): those of
/// [`Client`], under its parents.
pub struct NestedCalls<R> {
    client: Client,
    served: Arc<dyn Served>,
    /// Its path, the parents' keys in it: `trains/3/wagons`.
    path: String,
    slash: TrailingSlash,
    _resource: PhantomData<fn() -> R>,
}

impl<R: Resource> NestedCalls<R>
where
    R::Out: DeserializeOwned,
{
    /// Its list's path: `/trains/3/wagons`.
    pub fn path(&self) -> String {
        self.slash.apply(&format!("/{}", self.path))
    }

    fn object(&self, key: impl KeyFor<KeyOf<R::Model>>) -> String {
        self.slash
            .apply(&format!("/{}/{}", self.path, url_key::<R::Model>(key)))
    }

    /// `GET`: a page of the objects of its parent.
    pub fn list(&self) -> TypedList<R::Out> {
        TypedList {
            typed: Typed::new(self.client.get(&self.path()), 200),
            filters: <R::Filters as zeste_api::FilterSet<R::Model>>::NAMES,
            resource: std::any::type_name::<R>(),
        }
    }

    /// `GET …/<key>`: an object of its parent.
    pub fn retrieve(&self, key: impl KeyFor<KeyOf<R::Model>>) -> Typed<R::Out> {
        Typed::new(self.client.get(&self.object(key)), 200)
    }

    /// `POST`: an object created under its parent (a 201).
    pub fn create(&self, body: &impl Serialize) -> Typed<R::Out> {
        Typed::new(self.client.post(&self.path()).json(body), 201)
    }

    /// `PUT …/<key>`.
    pub fn update(
        &self,
        key: impl KeyFor<KeyOf<R::Model>>,
        body: &impl Serialize,
    ) -> Typed<R::Out> {
        Typed::new(self.client.put(&self.object(key)).json(body), 200)
    }

    /// `PATCH …/<key>`.
    pub fn partial_update(
        &self,
        key: impl KeyFor<KeyOf<R::Model>>,
        body: &impl Serialize,
    ) -> Typed<R::Out> {
        Typed::new(self.client.patch(&self.object(key)).json(body), 200)
    }

    /// `DELETE …/<key>`: its answer.
    pub fn destroy(&self, key: impl KeyFor<KeyOf<R::Model>>) -> RequestBuilder {
        self.client.delete(&self.object(key))
    }

    /// An action of the resource under its parent, as [`Client::action`].
    #[track_caller]
    pub fn action(&self, name: impl Into<ActionName<R>>) -> ActionCall<R> {
        let name = name.into().name;
        let Some(route) = self.served.actions().into_iter().find(|a| a.name == name) else {
            panic!(
                "`{name}` is not an action of `{}`",
                std::any::type_name::<R>()
            );
        };
        ActionCall {
            client: self.client.clone(),
            method: route.method.upper(),
            url: self.slash.apply(&route.url(Kind::Resource, &self.path)),
            object: route.detail,
            key: None,
            segments: Vec::new(),
            _host: PhantomData,
        }
    }
}
