//! An application, described once.
//!
//! An api crate gives one [`Api`]: its resources, each named once, and the
//! routes of its own beside them. The application gives one
//! [`Application`]: its domains' models, their APIs, how users sign in.
//! What an application wrote by hand before (the schema, the migrations,
//! the OpenAPI document, the state, the routes in each web framework)
//! follows from it.
//!
//! ```ignore
//! # // from: examples/hello/src/lib.rs#app
//! /// The API: its resources.
//! pub fn api() -> zeste::api::Api {
//!     zeste::api::Api::new("network").resource::<stations::StationResource>()
//! }
//!
//! /// The application: its models, its API.
//! pub fn app() -> zeste::Application {
//!     zeste::Application::new("Hello", env!("CARGO_PKG_VERSION"))
//!         .models(migrations())
//!         .api(api())
//! }
//! ```
//!
//! An api crate needs neither web framework: a resource is kept as
//! [`Served`], and the adapters, compiled once in this crate, mount it. Only
//! a crate that adds routes of its own ([`Api::axum`], [`Api::actix`])
//! depends on the framework it writes them for.
//!
//! [`Application`] and [`Api`] (the structs, their constructors) and what
//! they mount ([`Mounted`]) are here; the rest by concern: `api.rs` (a
//! domain's API), `settings.rs` (the application's switches), `parts.rs`
//! (what it is made of), `problems.rs` (what `zeste check` says of it),
//! `routes.rs` (its routes in each framework), `state.rs` (the state every
//! request is served with), `document.rs` (its OpenAPI documents).

mod api;
mod document;
mod files;
mod parts;
mod problems;
mod routes;
mod settings;
mod state;
mod translations;

pub use translations::Translations;

use std::sync::Arc;

use zeste_db::migrations::Domain;
use zeste_query::Table;

#[cfg(feature = "axum")]
use crate::auth::AppState;
use crate::auth::{Authenticate, NoAuth};
use crate::openapi::Document;
use crate::plugin::Plugins;
use crate::resource::Writes;
use crate::serve::{Serve, Served};
use crate::slash::TrailingSlash;
use crate::view::{ServeView, View};

pub use document::OpenApi;

type Describe = Arc<dyn Fn(Document) -> Document + Send + Sync>;
#[cfg(feature = "axum")]
type AxumRoutes = Arc<dyn Fn() -> axum::Router<AppState> + Send + Sync>;
#[cfg(feature = "actix")]
pub(crate) type ActixRoutes = Arc<dyn Fn(&mut actix_web::web::ServiceConfig) + Send + Sync>;

/// What can be added beside the resources, in a domain or in the
/// application: routes in either framework, and what they add to the
/// OpenAPI document.
#[derive(Clone, Default)]
pub(crate) struct Extra {
    /// Its views and endpoints, in the order they were given.
    pub(crate) views: Vec<Mounted>,
    pub(crate) describe: Vec<Describe>,
    #[cfg(feature = "axum")]
    axum: Vec<AxumRoutes>,
    #[cfg(feature = "actix")]
    actix: Vec<ActixRoutes>,
}

impl Extra {
    fn describe(&self, mut document: Document) -> Document {
        for view in &self.views {
            document = (view.describe)(document);
        }
        for describe in &self.describe {
            document = describe(document);
        }
        document
    }
}

/// A resource or a view, as an [`Api`] keeps it.
#[derive(Clone)]
pub struct Mounted {
    /// What the adapters serve.
    pub served: Arc<dyn Served>,
    describe: Describe,
    /// A nested form of a resource (`/trains/{train}/wagons`): mounted
    /// when nested routes are on.
    nested: bool,
    /// A resource's own routes that are not served: it keeps its nested
    /// forms only (`flat = false`).
    unserved: bool,
}

impl Mounted {
    /// The resource `R`'s own routes.
    fn resource<R: Writes>() -> Mounted {
        Mounted {
            served: Arc::new(Serve::<R>::default()),
            describe: Arc::new(|document: Document| document.resource::<R>()),
            nested: false,
            #[cfg(feature = "nested-routes")]
            unserved: !R::FLAT,
            #[cfg(not(feature = "nested-routes"))]
            unserved: false,
        }
    }

    /// A nested form of `R`.
    #[cfg(feature = "nested-routes")]
    fn nested<R: Writes>(nesting: crate::nesting::Nesting<R>) -> Mounted {
        let served = Arc::new(crate::nesting::ServeNested::new(nesting.clone()));
        Mounted {
            served,
            describe: Arc::new(move |document: Document| document.nested::<R>(&nesting)),
            nested: true,
            unserved: false,
        }
    }

    /// The view `V`.
    fn view<V: View>() -> Mounted {
        Mounted {
            served: Arc::new(ServeView::<V>::default()),
            describe: Arc::new(|document: Document| document.view::<V>()),
            nested: false,
            unserved: false,
        }
    }

    /// Is it a nested form of a resource (`/trains/{train}/wagons`)?
    pub fn is_nested(&self) -> bool {
        self.nested
    }

    /// How many parents its path names: none but for a nested form.
    fn depth(&self) -> usize {
        #[cfg(feature = "nested-routes")]
        if let Some(info) = self.served.nesting() {
            return info.parents.len();
        }
        0
    }
}

/// The API of a domain: its resources, its views, and routes of its own.
#[derive(Clone)]
pub struct Api {
    name: String,
    /// Its name for readers: `x-tagGroups`' group. The name when not
    /// given.
    title: Option<String>,
    resources: Vec<Mounted>,
    /// Its resources' nested forms, mounted when nested routes are on.
    nested: Vec<Mounted>,
    extra: Extra,
    /// Its own trailing slash, over the application's.
    trailing_slash: Option<TrailingSlash>,
    /// Whether its nested routes are mounted, over the application's.
    #[cfg(feature = "nested-routes")]
    nested_routes: Option<bool>,
}

impl Api {
    /// The API of the domain `name`: nothing mounted yet.
    pub fn new(name: &str) -> Api {
        Api {
            name: name.to_owned(),
            title: None,
            resources: Vec::new(),
            nested: Vec::new(),
            extra: Extra::default(),
            trailing_slash: None,
            #[cfg(feature = "nested-routes")]
            nested_routes: None,
        }
    }
}

/// A sign-in plugin's wrapping of the authenticator it falls back on.
pub(crate) type AuthWrapper = Arc<
    dyn Fn(Arc<dyn Authenticate>, &crate::plugin::Services) -> Arc<dyn Authenticate> + Send + Sync,
>;

/// An application: its domains' models, their APIs, how users sign in.
#[derive(Clone)]
pub struct Application {
    title: String,
    version: String,
    /// What the API is, for the OpenAPI document's readers.
    description: String,
    pub(crate) domains: Vec<Domain>,
    /// Tables no model describes, for the deletions: see
    /// [`Application::foreign_tables`].
    pub(crate) foreign: Vec<Table>,
    /// The statements written by hand that the checks prepare
    /// ([`Application::statements`]).
    pub(crate) statements: Vec<&'static dyn zeste_db::Checked>,
    /// [`Application::relations`].
    pub(crate) relations: Vec<zeste_query::Relation>,
    pub(crate) apis: Vec<Api>,
    /// The application's own authenticator (`.auth(..)`).
    pub(crate) auth: Arc<dyn Authenticate>,
    /// What the plugins wrap it in, in their order: applied when the
    /// application starts, so that `.auth(..)` and `.with(..)` may come in
    /// any order.
    pub(crate) auth_wrappers: Vec<AuthWrapper>,
    pub(crate) signs_in: bool,
    pub(crate) extra: Extra,
    pub(crate) plugins: Plugins,
    uuid_keys: zeste_query::UuidKeys,
    /// The pagination of the resources that do not say theirs.
    paging: crate::pagination::Paging,
    /// Whether the paths end with a `/`, for the domains that do not say.
    trailing_slash: TrailingSlash,
    /// Its rates, for the operations that do not say theirs.
    throttle: crate::throttle::Throttle,
    /// The proxies whose `X-Forwarded-For` is believed.
    trusted_proxies: Vec<crate::Proxy>,
    /// Whether the resources' nested forms are mounted, for the domains
    /// that do not say.
    #[cfg(feature = "nested-routes")]
    nested_routes: bool,
}

impl Application {
    /// An application without models, without routes, where every request
    /// is anonymous. `version` is usually `env!("CARGO_PKG_VERSION")`.
    pub fn new(title: &str, version: &str) -> Application {
        Application {
            title: title.to_owned(),
            version: version.to_owned(),
            description: String::new(),
            domains: Vec::new(),
            foreign: Vec::new(),
            statements: Vec::new(),
            relations: Vec::new(),
            apis: Vec::new(),
            auth: Arc::new(NoAuth),
            auth_wrappers: Vec::new(),
            signs_in: false,
            extra: Extra::default(),
            plugins: Plugins::default(),
            uuid_keys: zeste_query::UuidKeys::default(),
            paging: crate::pagination::Paging::default(),
            trailing_slash: TrailingSlash::Never,
            throttle: crate::throttle::Throttle::default(),
            trusted_proxies: Vec::new(),
            #[cfg(feature = "nested-routes")]
            nested_routes: true,
        }
    }
}
