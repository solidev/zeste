//! The application's routes: the table `zeste routes` prints, and the
//! routes in axum ([`Application::router`](super::Application::router),
//! with its CORS layer) and in actix-web
//! ([`Application::configure`](super::Application::configure)), in the
//! order each framework needs (views, then nested forms, the deepest
//! first, then the resources' own scopes).

use super::Application;
#[cfg(feature = "actix")]
use super::Mounted;
#[cfg(feature = "axum")]
use crate::auth::AppState;
#[cfg(feature = "actix")]
use crate::slash::TrailingSlash;

impl Application {
    /// Every route zeste mounts, as `(method, path, what serves it)`: the
    /// resources' operations and actions, the views' actions, the
    /// plugins' routes. Not the routes given to `.axum(..)` or
    /// `.actix(..)`, which zeste does not read.
    pub fn route_table(&self) -> Vec<(&'static str, String, String)> {
        let mut out = Vec::new();
        for (mounted, slash) in self.mounted_in_form() {
            let served = &mounted.served;
            let (kind, path) = (served.kind(), served.path());
            for route in crate::serve::routes(served.as_ref(), slash) {
                let by = format!("the {} `{path}` ({})", kind.name(), route.operation.name());
                #[cfg(feature = "nested-routes")]
                let by = match served.nesting() {
                    Some(info) => format!(
                        "the resource `{}` nested as `{}` ({})",
                        info.resource,
                        info.name,
                        route.operation.name()
                    ),
                    None => by,
                };
                out.push((route.method.upper(), route.url, by));
            }
        }
        for route in self.mounted_routes() {
            let url = match route.prefix() {
                Some(prefix) => format!("{prefix}/{{*rest}}"),
                None => route.path.clone(),
            };
            out.push((route.method.upper(), url, "a plugin's route".to_owned()));
        }
        out
    }

    /// The routes whose body may be larger or smaller than
    /// `ZESTE_BODY_LIMIT` (an action's `body_limit`, a resource's writes',
    /// a plugin's [`Route::body_limit`](crate::Route::body_limit)), as
    /// `(method, path, bytes)`: what `zeste routes` says beside them.
    pub fn body_limits(&self) -> Vec<(&'static str, String, u64)> {
        let mut out = Vec::new();
        for (mounted, slash) in self.mounted_in_form() {
            let served = mounted.served.as_ref();
            for route in crate::serve::routes(served, slash) {
                let own = match route.operation {
                    crate::Operation::Action { transfer, .. } => transfer.body_limit,
                    crate::Operation::Create | crate::Operation::Update { .. } => {
                        served.body_limit()
                    }
                    _ => None,
                };
                if let Some(bytes) = own {
                    out.push((route.method.upper(), route.url, bytes));
                }
            }
        }
        for route in self.mounted_routes() {
            if let Some(bytes) = route.body_limit {
                out.push((route.method.upper(), route.path.clone(), bytes));
            }
        }
        out
    }

    /// Every route of the application, in axum, with its CORS
    /// ([`Cors`](crate::cors::Cors)) around them all: a preflight to a
    /// path the application does not serve is answered too (its `404` is
    /// a route of the router, before the layer).
    #[cfg(feature = "axum")]
    pub fn router(&self, state: AppState) -> axum::Router {
        self.whole_router().with_state(state)
    }

    /// Whether the application or one of its domains was given axum's own
    /// routes.
    #[cfg(feature = "axum")]
    pub(crate) fn has_own_axum(&self) -> bool {
        !self.extra.axum.is_empty() || self.apis.iter().any(|api| api.has_own_axum())
    }

    /// [`router`](Application::router) before it is given its state.
    #[cfg(feature = "axum")]
    pub(crate) fn whole_router(&self) -> axum::Router<AppState> {
        let router = self.bare_routes();
        let router = match &self.plugins.fallback {
            Some(fallback) => router.fallback(crate::axum::fallback(fallback.clone())),
            None => router,
        };
        match crate::cors::of(&self.plugins.services) {
            Some(cors) if self.plugins.fallback.is_none() => router
                .fallback(|| async { axum::http::StatusCode::NOT_FOUND })
                .layer(cors.layer()),
            Some(cors) => router.layer(cors.layer()),
            None => router,
        }
    }

    /// The same, before it is given its state: to merge or nest it. Its
    /// CORS covers its routes (the application that merges it answers the
    /// paths it does not serve).
    #[cfg(feature = "axum")]
    pub fn routes(&self) -> axum::Router<AppState> {
        let router = self.bare_routes();
        match crate::cors::of(&self.plugins.services) {
            Some(cors) => router.layer(cors.layer()),
            None => router,
        }
    }

    #[cfg(feature = "axum")]
    fn bare_routes(&self) -> axum::Router<AppState> {
        let mut router = axum::Router::new();
        for api in &self.apis {
            router = router.merge(api.router_in(self.slash_of(api), self.nests(api)));
        }
        for view in &self.extra.views {
            router = router.merge(crate::axum::serve(view.served.clone(), self.trailing_slash));
        }
        for routes in &self.extra.axum {
            router = router.merge(crate::panics::axum_routes(routes()));
        }
        for route in self.mounted_routes() {
            router = router.merge(crate::axum::route(route));
        }
        router
    }

    /// The application's CORS for actix-web, to wrap its `App` with
    /// (`App::new().wrap(app.actix_cors())`): a middleware is the `App`'s,
    /// not a route's. Without CORS, it does nothing.
    #[cfg(feature = "actix")]
    pub fn actix_cors(&self) -> actix_web::middleware::Condition<actix_cors::Cors> {
        match crate::cors::of(&self.plugins.services) {
            Some(cors) => actix_web::middleware::Condition::new(true, cors.actix()),
            None => actix_web::middleware::Condition::new(false, actix_cors::Cors::default()),
        }
    }

    /// Every route of the application, in actix-web. The `App` must hold a
    /// `web::Data<AppState>`:
    ///
    /// ```ignore
    /// # // from: examples/api/src/serve.rs#actix
    /// App::new()
    ///     .app_data(web::Data::new(state.clone()))
    ///     .wrap(app.actix_cors())
    ///     .wrap(middleware::Compress::default())
    ///     .configure(|cfg| app.configure(cfg))
    /// ```
    #[cfg(feature = "actix")]
    pub fn configure(&self, cfg: &mut actix_web::web::ServiceConfig) {
        // actix-web takes the first route that matches: a tail at the
        // site's root (`/*`, a front end's `Assets`) would hide every
        // route after it, so it comes after the resources.
        let (at_root, routes): (Vec<_>, Vec<_>) = self
            .mounted_routes()
            .into_iter()
            .partition(|route| route.prefix() == Some(""));
        for route in routes {
            crate::actix::route(cfg, route);
        }
        // The views before the resources: a view under a resource's path
        // is not one of its objects.
        for view in &self.extra.views {
            crate::actix::serve_view(cfg, view.served.clone(), self.trailing_slash);
        }
        for api in &self.apis {
            api.configure_views(cfg, self.slash_of(api));
        }
        // The nested forms of every domain, the deepest first, before any
        // resource's own scope.
        let mut nested: Vec<(&Mounted, TrailingSlash)> = self
            .apis
            .iter()
            .flat_map(|api| {
                let slash = self.slash_of(api);
                api.served(self.nests(api))
                    .filter(|m| m.nested)
                    .map(move |m| (m, slash))
            })
            .collect();
        nested.sort_by_key(|(m, _)| std::cmp::Reverse(m.depth()));
        for (mounted, slash) in nested {
            cfg.service(crate::actix::serve(mounted.served.clone(), slash));
        }
        for api in &self.apis {
            api.configure_resources(cfg, self.slash_of(api));
        }
        for route in at_root {
            crate::actix::route(cfg, route);
        }
        // The routes of `.actix(..)`, the domains' and the application's,
        // in one scope of no prefix whose middleware makes a panic a 500:
        // after every other route (such a scope is matched by every path).
        let own: Vec<_> = self
            .apis
            .iter()
            .flat_map(|api| api.own_actix())
            .chain(&self.extra.actix)
            .cloned()
            .collect();
        if !own.is_empty() {
            crate::panics::actix_routes(cfg, own);
        }
        if let Some(fallback) = &self.plugins.fallback {
            crate::actix::fallback(cfg, fallback.clone());
        }
    }
}
