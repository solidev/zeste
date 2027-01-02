//! What an [`Api`] (a domain's API) is given and says: its trailing slash
//! and nested routes, its resources, views, endpoints and routes of its
//! own, its part of the OpenAPI document, its routes in axum and in
//! actix-web. Served alone (`Api::router`, `Api::configure`) or through
//! the [`Application`](super::Application), which passes its own
//! settings to the `_in` forms.

use std::sync::Arc;

use super::{Api, Mounted};
#[cfg(feature = "axum")]
use crate::auth::AppState;
use crate::openapi::Document;
use crate::resource::Writes;
use crate::slash::TrailingSlash;
use crate::view::View;

impl Api {
    /// Whether this domain's paths end with a `/`, over the application's
    /// setting ([`Application::trailing_slash`](super::Application::trailing_slash)): its resources, views and
    /// endpoints (`/legacy/trains/`). DRF's `trailing_slash` of one
    /// router.
    pub fn trailing_slash(mut self, slash: TrailingSlash) -> Api {
        self.trailing_slash = Some(slash);
        self
    }

    /// Its own trailing slash, when it was given one.
    pub fn slash(&self) -> Option<TrailingSlash> {
        self.trailing_slash
    }

    /// Whether its resources' nested forms are mounted
    /// (`/trains/{train}/wagons`), over the application's setting
    /// ([`Application::nested_routes`](super::Application::nested_routes)): as the trailing slash, a domain
    /// may say its own. `ZESTE_NESTED_ROUTES=off` turns them all off.
    #[cfg(feature = "nested-routes")]
    pub fn nested_routes(mut self, on: bool) -> Api {
        self.nested_routes = Some(on);
        self
    }

    /// Whether its nested forms are mounted when it is served alone (its
    /// own setting, on by default; the environment's over it).
    fn nests(&self) -> bool {
        #[cfg(feature = "nested-routes")]
        {
            self.nested_routes.unwrap_or(true) && !crate::nesting::switched_off()
        }
        #[cfg(not(feature = "nested-routes"))]
        false
    }

    /// What it serves: its resources' own routes (but those of a resource
    /// that keeps only its nested forms), their nested forms when
    /// `nests`, the deepest first (actix-web takes a path for the first
    /// scope whose prefix it has), then its views.
    pub(super) fn served(&self, nests: bool) -> impl Iterator<Item = &Mounted> {
        let mut nested: Vec<&Mounted> = match nests {
            true => self.nested.iter().collect(),
            false => Vec::new(),
        };
        nested.sort_by_key(|m| std::cmp::Reverse(m.depth()));
        nested
            .into_iter()
            .chain(self.resources.iter().filter(|m| !m.unserved))
            .chain(&self.extra.views)
    }

    /// Its name for readers (`Structures`, `Les structures`): the title of
    /// its group of tags in the OpenAPI document (`x-tagGroups`), and of
    /// its document in the docs. The domain's name when not given.
    pub fn title(mut self, title: &str) -> Api {
        self.title = Some(title.to_owned());
        self
    }

    /// Its title, or its name.
    pub fn heading(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.name)
    }

    /// Mounts the resource `R`: in every web framework zeste is built with,
    /// and in the OpenAPI document.
    ///
    /// Its pipeline is compiled here, in the crate that calls this.
    ///
    /// Its nested forms (`nested(..)` in its attribute) are mounted with
    /// it, when nested routes are on.
    pub fn resource<R: Writes>(mut self) -> Api {
        self.resources.push(Mounted::resource::<R>());
        #[cfg(feature = "nested-routes")]
        for nesting in R::nestings() {
            self.nested.push(Mounted::nested::<R>(nesting));
        }
        self
    }

    /// Mounts the view `V` ([`View`]): its actions, in every web framework
    /// zeste is built with, and in the OpenAPI document.
    pub fn view<V: View>(mut self) -> Api {
        self.extra.views.push(Mounted::view::<V>());
        self
    }

    /// Mounts an endpoint, a function marked `#[endpoint(..)]`:
    /// `.endpoint(payment_webhook)`. A view of one action.
    pub fn endpoint<E: View>(self, _endpoint: E) -> Api {
        self.view::<E>()
    }

    /// Routes of this domain that are neither resources nor views, in
    /// axum: what is not JSON (static files, a WebSocket, server-sent
    /// events). Their state is the [`AppState`].
    #[cfg(feature = "axum")]
    pub fn axum(
        mut self,
        routes: impl Fn() -> axum::Router<AppState> + Send + Sync + 'static,
    ) -> Api {
        self.extra.axum.push(Arc::new(routes));
        self
    }

    /// Routes of this domain that are neither resources nor views, in
    /// actix-web.
    #[cfg(feature = "actix")]
    pub fn actix(
        mut self,
        routes: impl Fn(&mut actix_web::web::ServiceConfig) + Send + Sync + 'static,
    ) -> Api {
        self.extra.actix.push(Arc::new(routes));
        self
    }

    /// Adds to the OpenAPI document what the routes of [`Api::axum`] or
    /// [`Api::actix`] serve ([`Document::path`]).
    pub fn describe(
        mut self,
        describe: impl Fn(Document) -> Document + Send + Sync + 'static,
    ) -> Api {
        self.extra.describe.push(Arc::new(describe));
        self
    }

    /// Its domain's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The resources, in the order they were given: their own routes
    /// (served or not: [`Mounted::is_nested`]).
    pub fn resources(&self) -> &[Mounted] {
        &self.resources
    }

    /// Their nested forms, in the order they were given: mounted when
    /// nested routes are on.
    pub fn nested(&self) -> &[Mounted] {
        &self.nested
    }

    /// The views and endpoints, in the order they were given.
    pub fn views(&self) -> &[Mounted] {
        &self.extra.views
    }

    /// Adds this domain to the OpenAPI document, its tags in its group,
    /// its paths in its own trailing slash when it has one (the
    /// document's otherwise).
    ///
    /// Its nested forms are in it when its own setting does not turn
    /// them off: [`Application::document_of`](super::Application::document_of) for the application's.
    pub fn document(&self, document: Document) -> Document {
        self.document_in(document, self.nests())
    }

    pub(super) fn document_in(&self, mut document: Document, nests: bool) -> Document {
        document = document.group(&self.name, self.heading());
        if let Some(slash) = self.trailing_slash {
            document = document.with_trailing_slash(slash);
        }
        // Each resource, then its nested forms: in the order given.
        for resource in &self.resources {
            if !resource.unserved {
                document = (resource.describe)(document);
            }
            let id = resource.served.type_id();
            for nested in self.nested.iter().filter(|m| m.served.type_id() == id) {
                if nests {
                    document = (nested.describe)(document);
                }
            }
        }
        self.extra.describe(document)
    }

    /// The routes of this domain, in axum, in its own trailing slash
    /// ([`Never`](TrailingSlash::Never) when it has none: the application
    /// gives its own).
    #[cfg(feature = "axum")]
    pub fn router(&self) -> axum::Router<AppState> {
        self.router_in(self.trailing_slash.unwrap_or_default(), self.nests())
    }

    #[cfg(feature = "axum")]
    pub(super) fn router_in(&self, slash: TrailingSlash, nests: bool) -> axum::Router<AppState> {
        let mut router = axum::Router::new();
        for resource in self.served(nests) {
            router = router.merge(crate::axum::serve(resource.served.clone(), slash));
        }
        for routes in &self.extra.axum {
            router = router.merge(crate::panics::axum_routes(routes()));
        }
        router
    }

    #[cfg(feature = "axum")]
    pub(super) fn has_own_axum(&self) -> bool {
        !self.extra.axum.is_empty()
    }

    /// The routes of this domain, in actix-web. The `App` must hold a
    /// `web::Data<AppState>`.
    /// Its own trailing slash, or [`Never`](TrailingSlash::Never).
    #[cfg(feature = "actix")]
    pub fn configure(&self, cfg: &mut actix_web::web::ServiceConfig) {
        let slash = self.trailing_slash.unwrap_or_default();
        self.configure_views(cfg, slash);
        self.configure_nested(cfg, slash, self.nests());
        self.configure_resources(cfg, slash);
    }

    /// Its nested forms when `nests`, the deepest first: before every
    /// resource's own scope, which would take `/trains/3/wagons` for
    /// one of its objects.
    #[cfg(feature = "actix")]
    fn configure_nested(
        &self,
        cfg: &mut actix_web::web::ServiceConfig,
        slash: TrailingSlash,
        nests: bool,
    ) {
        for nested in self.served(nests).filter(|m| m.nested) {
            cfg.service(crate::actix::serve(nested.served.clone(), slash));
        }
    }

    /// Its views: before every resource, whose scope would take a view
    /// under its path for one of its objects.
    #[cfg(feature = "actix")]
    pub(super) fn configure_views(
        &self,
        cfg: &mut actix_web::web::ServiceConfig,
        slash: TrailingSlash,
    ) {
        for view in &self.extra.views {
            crate::actix::serve_view(cfg, view.served.clone(), slash);
        }
    }

    #[cfg(feature = "actix")]
    pub(super) fn configure_resources(
        &self,
        cfg: &mut actix_web::web::ServiceConfig,
        slash: TrailingSlash,
    ) {
        for resource in self.resources.iter().filter(|m| !m.unserved) {
            cfg.service(crate::actix::serve(resource.served.clone(), slash));
        }
    }

    /// Its routes of `.actix(..)`.
    #[cfg(feature = "actix")]
    pub(super) fn own_actix(&self) -> impl Iterator<Item = &super::ActixRoutes> {
        self.extra.actix.iter()
    }
}
