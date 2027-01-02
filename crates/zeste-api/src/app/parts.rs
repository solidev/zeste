//! What an application is made of: its plugins, health checks and
//! services, its domains' models, relations and foreign tables, its APIs,
//! its authenticator, its own views and routes; and what is read back of
//! them (the tables, the migrations, what is mounted, in which form).

use std::sync::Arc;

use zeste_db::migrations::Domain;
use zeste_query::Table;

use super::{Api, Application, Mounted};
#[cfg(feature = "axum")]
use crate::auth::AppState;
use crate::auth::Authenticate;
use crate::openapi::Document;
use crate::plugin::{Plugin, Route, Services, Setup};
use crate::slash::TrailingSlash;
use crate::view::View;

impl Application {
    /// Installs a plugin: a cache, metrics, a storage… (see
    /// [`plugin`](crate::plugin)).
    pub fn with(mut self, plugin: impl Plugin) -> Application {
        plugin.install(&mut Setup { app: &mut self });
        self
    }

    /// A readiness check of the application's own: see
    /// [`Setup::health`](crate::plugin::Setup::health).
    pub fn health<F, Fut>(mut self, name: &str, check: F) -> Application
    where
        F: Fn(crate::AppState) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<Option<String>, String>> + Send + 'static,
    {
        self.plugins
            .checks
            .push(crate::plugin::Check::new(name, check));
        self
    }

    /// A value of the application's own that requests share, found by its
    /// type ([`Ctx::service`](crate::Ctx::service)).
    pub fn service<T: std::any::Any + Send + Sync>(mut self, value: T) -> Application {
        self.plugins.services.insert(value);
        self
    }

    /// What the plugins and the application share: for a job or a test
    /// that makes its own [`Ctx`](crate::Ctx).
    pub fn services(&self) -> Services {
        self.plugins.services.clone()
    }

    /// The commands the plugins added.
    pub fn plugin_commands(&self) -> &[crate::plugin::PluginCommand] {
        &self.plugins.commands
    }

    /// What the plugins change of a test's state ([`Setup::on_test`](crate::plugin::Setup::on_test)),
    /// run by `zeste::testing::Test`.
    pub fn test_hooks(&self) -> &[crate::plugin::TestHook] {
        &self.plugins.tests
    }

    /// The routes the plugins added, as they declared them: see
    /// [`Application::mounted_routes`] for their paths as served.
    pub fn plugin_routes(&self) -> &[Route] {
        &self.plugins.routes
    }

    /// The models of a domain: its tables and its migrations (what the
    /// models crate's `migrations()` returns).
    pub fn models(mut self, domain: Domain) -> Application {
        self.domains.push(domain);
        self
    }

    /// Relations declared apart from their models, by a crate that sees
    /// both (`zeste::relations!`, `#[derive(zeste::Relation)]`): what that
    /// crate's `relations()` returns. The check of the schema (`check`,
    /// `zeste::testing::check`) counts the keys they follow as followed.
    /// Given several times, they add up.
    pub fn relations(mut self, relations: Vec<zeste_query::Relation>) -> Application {
        self.relations.extend(relations);
        self
    }

    /// The relations given ([`Application::relations`]).
    pub fn declared_relations(&self) -> &[zeste_query::Relation] {
        &self.relations
    }

    /// Tables of the database that no model describes, known by their keys
    /// ([`Table::foreign`]): a deletion cascades into them, empties their
    /// keys or is refused by them, as the old application's would. Never
    /// migrated; `dbcheck` checks they exist. Given several times, they
    /// add up.
    pub fn foreign_tables(mut self, tables: Vec<Table>) -> Application {
        self.foreign.extend(tables);
        self
    }

    /// The foreign tables given.
    pub fn foreign(&self) -> &[Table] {
        &self.foreign
    }

    /// Statements written by hand (`zeste::db::Statement`, a domain's
    /// `statements()`): `zeste check` holds each one's `$n` to its
    /// parameters, `zeste dbcheck` prepares it against the database and
    /// compares its parameters and columns with its types.
    pub fn statements(mut self, statements: Vec<&'static dyn zeste_db::Checked>) -> Application {
        self.statements.extend(statements);
        self
    }

    /// The statements given ([`Application::statements`]).
    pub fn checked_statements(&self) -> &[&'static dyn zeste_db::Checked] {
        &self.statements
    }

    /// The API of a domain (what the api crate's `api()` returns).
    pub fn api(mut self, api: Api) -> Application {
        self.apis.push(api);
        self
    }

    /// The authenticator requests go through: the application's own,
    /// wrapped by the sign-in plugins in their order.
    pub fn authenticator(&self) -> Arc<dyn Authenticate> {
        self.auth_wrappers
            .iter()
            .fold(self.auth.clone(), |inner, wrap| {
                wrap(inner, &self.plugins.services)
            })
    }

    /// How users sign in. Without it, every request is anonymous. A
    /// sign-in plugin (`zeste_auth::Auth`) wraps it, whether it is given
    /// before or after the plugin.
    pub fn auth(mut self, auth: impl Authenticate) -> Application {
        self.auth = Arc::new(auth);
        self.signs_in = true;
        self
    }

    /// What each request tells the database of its user: the settings
    /// every transaction it opens starts with (`set_config(name, value,
    /// true)`), for triggers that write who changed a row. `f` is given the
    /// request's identity, `None` for an anonymous one, and sets the same
    /// names either way:
    ///
    /// ```
    /// # use zeste_api::Application;
    /// # use zeste_db::Locals;
    /// # fn app(app: Application) -> Application {
    /// app.locals(|who| Locals::new().set("app.user_id", who.map(|u| u.id)))
    /// # }
    /// ```
    pub fn locals(
        mut self,
        f: impl Fn(Option<&crate::auth::Identity>) -> zeste_db::Locals + Send + Sync + 'static,
    ) -> Application {
        self.plugins
            .services
            .insert(crate::locals::RequestLocals(std::sync::Arc::new(f)));
        self
    }

    /// The user's key as `app.user_id`, the shortcut of
    /// [`Application::locals`] for an audit trigger.
    pub fn locals_user_id(self) -> Application {
        self.locals(|who| zeste_db::Locals::new().set("app.user_id", who.map(|u| u.id)))
    }

    /// A view that belongs to no domain ([`View`]).
    pub fn view<V: View>(mut self) -> Application {
        self.extra.views.push(Mounted::view::<V>());
        self
    }

    /// An endpoint that belongs to no domain (`#[endpoint(..)]`).
    pub fn endpoint<E: View>(self, _endpoint: E) -> Application {
        self.view::<E>()
    }

    /// The views and endpoints of no domain.
    pub fn views(&self) -> &[Mounted] {
        &self.extra.views
    }

    /// Routes of the application that belong to no domain and are not
    /// views, in axum: what is not JSON.
    #[cfg(feature = "axum")]
    pub fn axum(
        mut self,
        routes: impl Fn() -> axum::Router<AppState> + Send + Sync + 'static,
    ) -> Application {
        self.extra.axum.push(Arc::new(routes));
        self
    }

    /// Routes of the application that belong to no domain, in actix-web.
    #[cfg(feature = "actix")]
    pub fn actix(
        mut self,
        routes: impl Fn(&mut actix_web::web::ServiceConfig) + Send + Sync + 'static,
    ) -> Application {
        self.extra.actix.push(Arc::new(routes));
        self
    }

    /// Adds to the OpenAPI document what routes of the application's own
    /// serve ([`Document::path`]).
    pub fn describe(
        mut self,
        describe: impl Fn(Document) -> Document + Send + Sync + 'static,
    ) -> Application {
        self.extra.describe.push(Arc::new(describe));
        self
    }

    /// Whether [`Application::auth`] was given: without it nobody is
    /// signed in, and a rule for staff lets nobody through.
    pub fn signs_in(&self) -> bool {
        self.signs_in
    }

    /// The APIs, in the order they were given.
    pub fn apis(&self) -> &[Api] {
        &self.apis
    }

    /// Every table of the application: each domain's, put together. Not
    /// the foreign tables ([`Application::tables`]).
    pub fn schema(&self) -> Vec<Table> {
        self.domains
            .iter()
            .flat_map(|domain| domain.tables.iter().cloned())
            .collect()
    }

    /// The models' tables and the foreign ones: what a deletion walks
    /// (`ctx.tables()`).
    pub fn tables(&self) -> Vec<Table> {
        let mut tables = self.schema();
        tables.extend(self.foreign.iter().cloned());
        tables
    }

    /// The migrations of every domain.
    pub fn migrations(&self) -> &[Domain] {
        &self.domains
    }

    /// Every resource and view, as [`Application::mounted`], with the
    /// trailing slash its paths take.
    pub fn mounted_in_form(&self) -> impl Iterator<Item = (&Mounted, TrailingSlash)> {
        self.apis
            .iter()
            .flat_map(|api| {
                let slash = self.slash_of(api);
                api.served(self.nests(api)).map(move |m| (m, slash))
            })
            .chain(self.extra.views.iter().map(|m| (m, self.trailing_slash)))
    }

    /// The routes the plugins added, as they are mounted: in the
    /// application's trailing slash when they follow it
    /// ([`Route::follows_trailing_slash`]).
    pub fn mounted_routes(&self) -> Vec<Route> {
        self.plugins
            .routes
            .iter()
            .map(|route| {
                route
                    .mounted(self.trailing_slash)
                    .behind_throttle()
                    .behind_session()
            })
            .collect()
    }

    /// Every resource and view, of every domain and of the application,
    /// as they are served: the resources' nested forms among them when
    /// nested routes are on ([`Mounted::is_nested`]).
    pub fn mounted(&self) -> impl Iterator<Item = &Mounted> {
        self.apis
            .iter()
            .flat_map(|api| api.served(self.nests(api)))
            .chain(&self.extra.views)
    }
}
