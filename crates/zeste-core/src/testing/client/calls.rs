//! The typed calls of a [`Client`] ([`Client::retrieve`], [`Client::list`],
//! [`Client::create`]…): a resource's paths found by its type in the
//! application, its key typed as its model's.

use serde::Serialize;
use serde::de::DeserializeOwned;
use zeste_api::Resource;
use zeste_query::{KeyFor, KeyOf};

use super::{Client, RequestBuilder, Typed, TypedList, url_key};

impl Client {
    /// `/<path>`, in the form of its domain's trailing slash.
    #[track_caller]
    fn list_path<R: 'static>(&self) -> String {
        let (served, slash) = self.served_in_form::<R>();
        slash.apply(&format!("/{}", served.path()))
    }

    /// `/<path>/<key>`, in the same form.
    #[track_caller]
    fn object_path<R: 'static>(&self, key: String) -> String {
        let (served, slash) = self.served_in_form::<R>();
        slash.apply(&format!("/{}/{key}", served.path()))
    }

    /// `GET /<path>/<key>`: the object, read back as the resource's output.
    ///
    /// ```ignore
    /// # // from: examples/api/tests/api.rs#retrieve
    /// let station = client.retrieve::<StationResource>(brest).await;
    /// assert_eq!(station.city.as_deref(), Some("Brest"));
    /// ```
    ///
    /// The key is the model's (`StationId`) or a raw one (`3`): another
    /// table's key does not compile. Awaited, it fails the test unless
    /// the answer is a 200; [`Typed::send`] gives the answer whatever it is.
    #[track_caller]
    pub fn retrieve<R: Resource>(&self, key: impl KeyFor<KeyOf<R::Model>>) -> Typed<R::Out>
    where
        R::Out: DeserializeOwned,
    {
        let path = self.object_path::<R>(url_key::<R::Model>(key));
        Typed::new(self.get(&path), 200)
    }

    /// `GET /<path>`: a page of the resource's outputs. `.filter(name,
    /// value)` adds a filter the list has (another is refused).
    #[track_caller]
    pub fn list<R: Resource>(&self) -> TypedList<R::Out>
    where
        R::Out: DeserializeOwned,
    {
        let path = self.list_path::<R>();
        TypedList {
            typed: Typed::new(self.get(&path), 200),
            filters: <R::Filters as zeste_api::FilterSet<R::Model>>::NAMES,
            resource: std::any::type_name::<R>(),
        }
    }

    /// `POST /<path>` with `body`: the object created, as the output (a 201).
    #[track_caller]
    pub fn create<R: Resource>(&self, body: &impl Serialize) -> Typed<R::Out>
    where
        R::Out: DeserializeOwned,
    {
        let path = self.list_path::<R>();
        Typed::new(self.post(&path).json(body), 201)
    }

    /// `PUT /<path>/<key>` with `body`: the object, as the output.
    #[track_caller]
    pub fn update<R: Resource>(
        &self,
        key: impl KeyFor<KeyOf<R::Model>>,
        body: &impl Serialize,
    ) -> Typed<R::Out>
    where
        R::Out: DeserializeOwned,
    {
        let path = self.object_path::<R>(url_key::<R::Model>(key));
        Typed::new(self.put(&path).json(body), 200)
    }

    /// `PATCH /<path>/<key>` with `body`.
    #[track_caller]
    pub fn partial_update<R: Resource>(
        &self,
        key: impl KeyFor<KeyOf<R::Model>>,
        body: &impl Serialize,
    ) -> Typed<R::Out>
    where
        R::Out: DeserializeOwned,
    {
        let path = self.object_path::<R>(url_key::<R::Model>(key));
        Typed::new(self.patch(&path).json(body), 200)
    }

    /// `DELETE /<path>/<key>`: its answer.
    #[track_caller]
    pub fn destroy<R: Resource>(&self, key: impl KeyFor<KeyOf<R::Model>>) -> RequestBuilder {
        let path = self.object_path::<R>(url_key::<R::Model>(key));
        self.delete(&path)
    }
}
