//! What an application can be given beyond its models and its APIs.
//!
//! A [`Plugin`] is a piece an application asks for (a cache, metrics, a
//! storage for files) with [`Application::with`](crate::Application::with).
//! It installs itself through a [`Setup`], which lets it add what a plugin
//! may add, and nothing else:
//!
//! - a **service**: a value the requests share, found again by its type
//!   ([`Ctx::service`](crate::Ctx::service));
//! - a **hook** around every resource call ([`Around`]);
//! - an **observer** of every statement and every committed write
//!   ([`Observe`]);
//! - **models** of its own (a table, its migrations), **APIs**, **routes**
//!   that are not resources ([`Route`]), and what they add to the OpenAPI
//!   document.
//!
//! An application that asks for no plugin pays for none: the hooks are an
//! empty list, the observers too.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::Arc;

use zeste_db::migrations::Domain;
use zeste_db::observe::Observe;

use crate::app::{Api, Application};
use crate::auth::{AppState, BoxFuture};
use crate::call::{Answer, Around, Request};
use crate::openapi::Document;
use crate::resource::Method;

/// Values shared by every request, one per type. Cheap to clone.
#[derive(Clone, Default)]
pub struct Services(Arc<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>);

impl Services {
    /// The service of type `T`, if one was given.
    pub fn get<T: Any + Send + Sync>(&self) -> Option<&T> {
        self.0.get(&TypeId::of::<T>())?.downcast_ref()
    }

    /// The same, shared: to keep it past the request.
    pub fn shared<T: Any + Send + Sync>(&self) -> Option<Arc<T>> {
        self.0.get(&TypeId::of::<T>())?.clone().downcast().ok()
    }

    /// Adds `value`, replacing the service of its type if there was one.
    pub fn insert<T: Any + Send + Sync>(&mut self, value: T) {
        self.insert_shared(Arc::new(value));
    }

    /// Adds a service already shared, replacing the one of its type.
    pub fn insert_shared<T: Any + Send + Sync>(&mut self, value: Arc<T>) {
        Arc::make_mut(&mut self.0).insert(TypeId::of::<T>(), value);
    }

    /// Has none been given?
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// A piece an application asks for: see the [module](self).
pub trait Plugin: Sized {
    /// Adds what the plugin needs to the application.
    fn install(self, setup: &mut Setup<'_>);
}

/// What a plugin may add to the application it is installed in.
pub struct Setup<'a> {
    pub(crate) app: &'a mut Application,
}

impl Setup<'_> {
    /// A value the requests share, found by its type.
    pub fn service<T: std::any::Any + Send + Sync>(&mut self, value: T) -> &mut Self {
        self.app.plugins.services.insert(value);
        self
    }

    /// The same, already shared with the plugin.
    pub fn service_shared<T: std::any::Any + Send + Sync>(&mut self, value: Arc<T>) -> &mut Self {
        self.app.plugins.services.insert_shared(value);
        self
    }

    /// A service given before (by another plugin, or by the application).
    pub fn find<T: std::any::Any + Send + Sync>(&self) -> Option<Arc<T>> {
        self.app.plugins.services.shared()
    }

    /// A hook around every resource call. Hooks run in the order they were
    /// given, the first outermost.
    pub fn around(&mut self, hook: impl Around) -> &mut Self {
        self.app.plugins.around.push(Arc::new(hook));
        self
    }

    /// The same, shared with the plugin.
    pub fn around_shared(&mut self, hook: Arc<dyn Around>) -> &mut Self {
        self.app.plugins.around.push(hook);
        self
    }

    /// An observer of every statement of every database of the
    /// application, and of what their writes changed.
    pub fn observe(&mut self, observer: Arc<dyn Observe>) -> &mut Self {
        self.app.plugins.observers.push(observer);
        self
    }

    /// Models of the plugin's own: its tables and their migrations.
    pub fn models(&mut self, domain: Domain) -> &mut Self {
        self.app.domains.push(domain);
        self
    }

    /// Resources and routes of the plugin, as a domain's API.
    pub fn api(&mut self, api: Api) -> &mut Self {
        self.app.apis.push(api);
        self
    }

    /// A route that is not a resource, served by every web framework zeste
    /// is built with.
    pub fn route(&mut self, route: Route) -> &mut Self {
        self.app.plugins.routes.push(route);
        self
    }

    /// What answers a request that no route serves, whatever its method,
    /// instead of a bare 404: a site's 404 page. One per application: a
    /// second replaces the first. Its call's `rest` is the whole path.
    pub fn fallback<F, Fut>(&mut self, handler: F) -> &mut Self
    where
        F: Fn(RouteCall) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Answer> + Send + 'static,
    {
        self.app.plugins.fallback = Some(renewing(guarded_route(handler)));
        self
    }

    /// A command of the application's command line (`cache-clear`):
    /// given a [`CommandInput`], the application, the arguments after its
    /// name, and the database (`cmd.db()?`), as the application's own
    /// commands are.
    ///
    /// Its error is a [`CommandError`]: `?` converts any error into it, a
    /// `String` and a `&str` included.
    pub fn command<F, Fut>(&mut self, name: &str, about: &str, run: F) -> &mut Self
    where
        F: Fn(CommandInput) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<(), CommandError>> + Send + 'static,
    {
        self.app.plugins.commands.push(PluginCommand {
            name: name.to_owned(),
            about: about.to_owned(),
            run: Arc::new(move |cmd| Box::pin(run(cmd))),
        });
        self
    }

    /// A check of the application's readiness: what a health plugin's
    /// `/ready` runs (a server the plugin depends on answers). `Ok` with
    /// what is worth showing, `Err` with why it fails.
    pub fn health<F, Fut>(&mut self, name: &str, check: F) -> &mut Self
    where
        F: Fn(AppState) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<Option<String>, String>> + Send + 'static,
    {
        self.app.plugins.checks.push(Check::new(name, check));
        self
    }

    /// Replaces how requests sign in, given the authenticator the
    /// application has (to fall back on): a sign-in plugin's. Applied when
    /// the application starts, over its `.auth(..)` wherever it is given,
    /// with the services every plugin has given by then.
    pub fn wrap_auth(
        &mut self,
        wrap: impl Fn(
            Arc<dyn crate::auth::Authenticate>,
            &Services,
        ) -> Arc<dyn crate::auth::Authenticate>
        + Send
        + Sync
        + 'static,
    ) -> &mut Self {
        self.app.auth_wrappers.push(Arc::new(wrap));
        self.app.signs_in = true;
        self
    }

    /// A resource option the plugin reads (`call.option(name)`), of this
    /// kind: what `check` holds the resources' `options(..)` to, so that
    /// a misspelt or mistyped one is reported rather than ignored.
    pub fn option(
        &mut self,
        name: &'static str,
        kind: OptionKind,
        about: &'static str,
    ) -> &mut Self {
        self.app
            .plugins
            .options
            .push(OptionDecl { name, kind, about });
        self
    }

    /// The environment variables the plugin reads (`ZESTE_CACHE_URL`), so
    /// that a variable named `ZESTE_…` that nothing reads, a misspelt one,
    /// is reported when the application starts
    /// ([`Application::unread_settings`]).
    pub fn variables(&mut self, names: &[&'static str]) -> &mut Self {
        self.app.plugins.variables.extend(names);
        self
    }

    /// A format lists and objects can be exported in (`?format=xlsx`):
    /// see [`crate::export`].
    pub fn format(&mut self, format: impl crate::export::Format) -> &mut Self {
        self.app.plugins.formats.push(Arc::new(format));
        self
    }

    /// A check of the application as it is put together, which `zeste
    /// check` (and `zeste::testing::problems`, and the start's log) runs:
    /// what only the whole application tells (zeste-auth's routes that send
    /// mails, and no mailer). Each problem is a sentence.
    pub fn problems(
        &mut self,
        check: impl Fn(&Application) -> Vec<String> + Send + Sync + 'static,
    ) -> &mut Self {
        self.app.plugins.problems.push(Arc::new(check));
        self
    }

    /// A warning of the application as it is put together: what `zeste
    /// check` says without refusing it (a choice that may be right, which
    /// zeste cannot tell). Each warning is a sentence.
    pub fn warnings(
        &mut self,
        check: impl Fn(&Application) -> Vec<String> + Send + Sync + 'static,
    ) -> &mut Self {
        self.app.plugins.warnings.push(Arc::new(check));
        self
    }

    /// What the plugin changes of the state a test serves with, when
    /// `zeste::testing::Test` makes it: the mailer's transport made a
    /// memory the test reads (`t.mail()`), a service of the test's own.
    /// Run in the order the plugins were installed; never outside tests.
    pub fn on_test(
        &mut self,
        hook: impl Fn(&mut crate::AppState) + Send + Sync + 'static,
    ) -> &mut Self {
        self.app.plugins.tests.push(Arc::new(hook));
        self
    }

    /// What the plugin's routes add to the OpenAPI document.
    pub fn describe(
        &mut self,
        describe: impl Fn(Document) -> Document + Send + Sync + 'static,
    ) -> &mut Self {
        self.app.extra.describe.push(Arc::new(describe));
        self
    }
}

/// What the plugins of an application gave it.
#[derive(Clone, Default)]
pub(crate) struct Plugins {
    pub services: Services,
    pub around: Vec<Arc<dyn Around>>,
    pub observers: Vec<Arc<dyn Observe>>,
    pub routes: Vec<Route>,
    pub commands: Vec<PluginCommand>,
    pub checks: Vec<Check>,
    pub formats: Vec<Arc<dyn crate::export::Format>>,
    /// The resource options the plugins read ([`Setup::option`]).
    pub options: Vec<OptionDecl>,
    /// The environment variables the plugins read ([`Setup::variables`]).
    pub variables: Vec<&'static str>,
    /// What the plugins check of the application ([`Setup::problems`]).
    pub problems: Vec<ProblemsFn>,
    /// What the plugins warn of ([`Setup::warnings`]).
    pub warnings: Vec<ProblemsFn>,
    /// What answers a request no route serves ([`Setup::fallback`]).
    pub fallback: Option<RouteFn>,
    /// The routes the plugins list beside zeste's ([`Setup::listed`]).
    pub listed: Vec<(String, crate::listed::ListedFn)>,
    /// What the plugins change of a test's state ([`Setup::on_test`]).
    pub tests: Vec<TestHook>,
}

/// What a plugin changes of the state a test serves with
/// ([`Setup::on_test`]).
pub type TestHook = Arc<dyn Fn(&mut crate::AppState) + Send + Sync>;

/// What a plugin checks of the application ([`Setup::problems`]): its
/// problems, said by `zeste check` and when the application starts.
pub type ProblemsFn = Arc<dyn Fn(&Application) -> Vec<String> + Send + Sync>;

/// What a resource option holds: `options(cache_ttl = 30, cache_by = "mode")`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionKind {
    /// `name` alone, or `name = true`.
    Bool,
    /// An integer: `name = 30`.
    Int,
    /// Text: `name = "fr"`.
    Str,
    /// One of these texts: `cache_by = "groups"`.
    OneOf(&'static [&'static str]),
}

/// A resource option a plugin reads, as it declares it.
#[derive(Debug, Clone)]
pub struct OptionDecl {
    /// Its name, as a resource writes it.
    pub name: &'static str,
    /// What it holds.
    pub kind: OptionKind,
    /// What it does, for `zeste check`'s message when a resource gives it a
    /// value of another kind.
    pub about: &'static str,
}

/// A readiness check: `Ok(None)` ready, `Ok(Some(detail))` ready with a
/// detail, `Err(why)` not ready.
pub type CheckFn =
    Arc<dyn Fn(AppState) -> BoxFuture<'static, Result<Option<String>, String>> + Send + Sync>;

/// A check of readiness ([`Setup::health`]).
#[derive(Clone)]
pub struct Check {
    /// Its name, in the readiness answer.
    pub name: String,
    /// What it runs.
    pub run: CheckFn,
}

impl Check {
    /// The check `name`, running `check` on the application's state.
    pub fn new<F, Fut>(name: &str, check: F) -> Check
    where
        F: Fn(AppState) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<Option<String>, String>> + Send + 'static,
    {
        Check {
            name: name.to_owned(),
            run: Arc::new(move |state| Box::pin(check(state))),
        }
    }
}

/// Every readiness check the plugins and the application declared: a
/// service of the application's state.
#[derive(Clone, Default)]
pub struct HealthChecks(pub Arc<[Check]>);

/// What a command fails with: any error, `?` converts it.
pub type CommandError = Box<dyn std::error::Error + Send + Sync>;

/// What a command is given: the application, the arguments after its
/// name, and the database the command line names, connected when the
/// command asks for it. The same for the application's commands and the
/// plugins'.
pub struct CommandInput {
    /// The application.
    pub app: Application,
    /// The arguments after the command's name.
    pub args: Vec<String>,
    /// The database's address, or why there is none.
    database: Result<String, String>,
    /// A database already connected: a test's ([`CommandInput::on`]).
    db: Option<zeste_db::Db>,
    /// The answers to give the questions, in order, in place of the
    /// terminal's: a test's ([`CommandInput::answers`]).
    answers: Option<std::sync::Mutex<std::collections::VecDeque<String>>>,
    /// Variables read in place of the environment's: a test's.
    variables: HashMap<String, String>,
}

impl CommandInput {
    /// `database` is the address `--database`, `DATABASE_URL` or `--to`
    /// gave, or why there is none.
    pub fn new(app: Application, args: Vec<String>, database: Result<String, String>) -> Self {
        CommandInput {
            app,
            args,
            database,
            db: None,
            answers: None,
            variables: HashMap::new(),
        }
    }

    /// A command run on a database already connected: what a test runs
    /// (`t.command(..)`, in `zeste::testing`).
    pub fn on(app: Application, args: Vec<String>, db: zeste_db::Db) -> Self {
        CommandInput {
            db: Some(db),
            ..CommandInput::new(app, args, Err("a database given".to_owned()))
        }
    }

    /// The answers to the questions the command asks
    /// ([`CommandInput::ask`], [`CommandInput::ask_secret`]), in order, in
    /// place of a terminal's: a test's. A question past the last answer is
    /// an error.
    pub fn answers<S: Into<String>>(mut self, answers: impl IntoIterator<Item = S>) -> Self {
        self.answers = Some(std::sync::Mutex::new(
            answers.into_iter().map(Into::into).collect(),
        ));
        self
    }

    /// A variable the command reads ([`CommandInput::var`]) set for it
    /// alone: a test's, without changing the process's environment.
    pub fn variable(mut self, name: &str, value: &str) -> Self {
        self.variables.insert(name.to_owned(), value.to_owned());
        self
    }

    /// The environment variable `name`, or the one given to this command
    /// ([`CommandInput::variable`]); one set to nothing is one not set.
    pub fn var(&self, name: &str) -> Option<String> {
        match self.variables.get(name) {
            Some(value) => Some(value.clone()).filter(|v| !v.is_empty()),
            None => zeste_db::settings::text(name),
        }
    }

    /// The database, connected: an error when the command line names none
    /// (a command that does not ask for it needs none).
    pub fn db(&self) -> Result<zeste_db::Db, CommandError> {
        if let Some(db) = &self.db {
            return Ok(db.clone());
        }
        let url = self.database.clone()?;
        Ok(zeste_db::Db::connect(&url)?)
    }

    /// The database's address, as it was given.
    pub fn database_url(&self) -> Result<&str, CommandError> {
        self.database.as_deref().map_err(|why| why.clone().into())
    }

    /// Whether the command may ask questions: answers were given, or it
    /// runs on a terminal.
    pub fn interactive(&self) -> bool {
        use std::io::IsTerminal as _;
        self.answers.is_some() || std::io::stdin().is_terminal()
    }

    /// Asks `question` (`Username: `) and reads a line, without its end.
    pub fn ask(&self, question: &str) -> Result<String, CommandError> {
        if let Some(answer) = self.given(question)? {
            return Ok(answer);
        }
        use std::io::Write as _;
        print!("{question}");
        std::io::stdout().flush()?;
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line)? == 0 {
            return Err("no answer: the input ended".into());
        }
        Ok(line.trim_end_matches(['\r', '\n']).to_owned())
    }

    /// The same, the answer not shown as it is typed: a password.
    pub fn ask_secret(&self, question: &str) -> Result<String, CommandError> {
        if let Some(answer) = self.given(question)? {
            return Ok(answer);
        }
        Ok(rpassword::prompt_password(question)?)
    }

    /// The next answer given, when answers were given.
    fn given(&self, question: &str) -> Result<Option<String>, CommandError> {
        let Some(answers) = &self.answers else {
            return Ok(None);
        };
        let mut answers = answers.lock().map_err(|_| "the answers, poisoned")?;
        match answers.pop_front() {
            Some(answer) => Ok(Some(answer)),
            None => Err(format!("no answer left for the question `{}`", question.trim()).into()),
        }
    }
}

/// What a plugin's command runs.
pub type CommandFn =
    Arc<dyn Fn(CommandInput) -> BoxFuture<'static, Result<(), CommandError>> + Send + Sync>;

/// A command a plugin adds to the application's command line.
#[derive(Clone)]
pub struct PluginCommand {
    /// Its name on the command line.
    pub name: String,
    /// What it does, in the command line's help.
    pub about: String,
    /// What it runs.
    pub run: CommandFn,
}

/// What a [`Route`]'s handler is given.
pub struct RouteCall {
    /// The application's state.
    pub state: AppState,
    /// The request, as the adapter read it.
    pub request: Request,
    /// What the path's tail matched, for a path that ends with `/*`.
    pub rest: Option<String>,
}

impl RouteCall {
    /// The answer of `error`, its sentence in the request's language
    /// (`?lang=`, `Accept-Language`, among the application's), as the
    /// API answers it: what a route answers rather than
    /// `Answer::error`, which says it in English.
    pub fn error(&self, error: &crate::ApiError) -> Answer {
        let lang = crate::langs::Chosen::of_request(&self.state.services, &self.request);
        Answer::error_in(error, &lang)
    }
}

/// What a [`Route`] runs: its answer to a request.
pub type RouteFn = Arc<dyn Fn(RouteCall) -> BoxFuture<'static, Answer> + Send + Sync>;

/// A route that is not a resource, written once for both web frameworks:
/// `/metrics`, the files of a local storage.
#[derive(Clone)]
pub struct Route {
    /// Its HTTP method.
    pub method: Method,
    /// `/metrics`; a path that ends with `/*` matches everything below it
    /// (`/media/*`), and gives the handler what it matched.
    pub path: String,
    /// What it runs.
    pub handler: RouteFn,
    /// Whether its path takes the application's trailing slash
    /// ([`Route::follows_trailing_slash`]); `false`, the path as it is
    /// written whatever the setting (`/metrics`, `/openapi.json`).
    pub follows_slash: bool,
    /// Counted by the application's throttle ([`Route::throttled`]).
    pub throttled: bool,
    /// The largest body it reads, in bytes ([`Route::body_limit`]):
    /// `ZESTE_BODY_LIMIT` when `None`.
    pub body_limit: Option<u64>,
    /// Serves the same whoever asks ([`Route::without_session`]).
    pub sessionless: bool,
}

/// `handler` given its request with its session renewed
/// ([`crate::session::Renewal`]), its answer setting the cookies.
fn renewing(handler: RouteFn) -> RouteFn {
    Arc::new(move |mut call: RouteCall| {
        let handler = handler.clone();
        Box::pin(async move {
            let (request, owed) = crate::session::renewed(&call.state, call.request).await;
            call.request = request;
            let mut answer = handler(call).await;
            owed.set_on(&mut answer);
            answer
        })
    })
}

/// A route's handler, whose panic is a 500 (see [`crate::call::guarded`]).
fn guarded_route<F, Fut>(handler: F) -> RouteFn
where
    F: Fn(RouteCall) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = Answer> + Send + 'static,
{
    let handler = Arc::new(handler);
    Arc::new(move |call| {
        let handler = handler.clone();
        Box::pin(crate::call::guarded("answering a route", async move {
            handler(call).await
        }))
    })
}

impl Route {
    /// A `GET` route.
    pub fn get<F, Fut>(path: &str, handler: F) -> Route
    where
        F: Fn(RouteCall) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Answer> + Send + 'static,
    {
        Route::new(Method::Get, path, handler)
    }

    /// A route that receives a body: a webhook.
    pub fn post<F, Fut>(path: &str, handler: F) -> Route
    where
        F: Fn(RouteCall) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Answer> + Send + 'static,
    {
        Route::new(Method::Post, path, handler)
    }

    /// A route that changes part of something: zeste-auth's `PATCH
    /// /auth/me`.
    pub fn patch<F, Fut>(path: &str, handler: F) -> Route
    where
        F: Fn(RouteCall) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Answer> + Send + 'static,
    {
        Route::new(Method::Patch, path, handler)
    }

    /// A route of any method.
    pub fn new<F, Fut>(method: Method, path: &str, handler: F) -> Route
    where
        F: Fn(RouteCall) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Answer> + Send + 'static,
    {
        Route {
            method,
            path: path.to_owned(),
            handler: guarded_route(handler),
            follows_slash: false,
            throttled: false,
            body_limit: None,
            sessionless: false,
        }
    }

    /// Serves the same whoever asks: a front end's files, an image. A
    /// browser's session is not renewed for it
    /// ([`crate::session::Renewal`]), so that its answer keeps its caching.
    pub fn without_session(mut self) -> Route {
        self.sessionless = true;
        self
    }

    /// The route, its request's session renewed unless it reads none
    /// ([`without_session`](Route::without_session)).
    pub(crate) fn behind_session(self) -> Route {
        if self.sessionless {
            return self;
        }
        Route {
            handler: renewing(self.handler.clone()),
            ..self
        }
    }

    /// The largest body it reads, in bytes, instead of `ZESTE_BODY_LIMIT`:
    /// a webhook that receives large files. Past it, a `413`.
    pub fn body_limit(mut self, bytes: u64) -> Route {
        self.body_limit = Some(bytes);
        self
    }

    /// The largest body it reads: its own, or `ZESTE_BODY_LIMIT`.
    pub(crate) fn limit(&self) -> usize {
        self.body_limit
            .map_or_else(crate::call::body_limit, crate::call::saturated)
    }

    /// Counted by the application's throttle, in its budget (its rates
    /// for anonymous requests and for users, [`crate::throttle`]): a
    /// plugin's route that is part of the API. Off by default: `/status`,
    /// `/metrics`, `/docs` and the files are not throttled.
    pub fn throttled(mut self) -> Route {
        self.throttled = true;
        self
    }

    /// The route, its handler behind the throttle when it is
    /// [`throttled`](Route::throttled).
    pub(crate) fn behind_throttle(self) -> Route {
        if !self.throttled {
            return self;
        }
        let handler = self.handler.clone();
        Route {
            handler: Arc::new(move |call: RouteCall| {
                let handler = handler.clone();
                Box::pin(async move {
                    let verdict = match call.state.throttling() {
                        Some(throttling) => {
                            throttling.check_route(&call.state, &call.request).await
                        }
                        None => None,
                    };
                    match verdict {
                        Some(verdict) if verdict.refused() => verdict.answer(),
                        _ => handler(call).await,
                    }
                })
            }),
            ..self
        }
    }

    /// The path without its tail, when it has one.
    pub fn prefix(&self) -> Option<&str> {
        self.path.strip_suffix("/*")
    }

    /// Its path takes the application's trailing slash
    /// ([`Application::trailing_slash`](crate::Application::trailing_slash)):
    /// `/auth/token` is served at `/auth/token/` under `Always`, and `/auth/token` is
    /// then a 404, as for the resources. A path with a tail (`/docs/*`)
    /// keeps it: the request's path below it must end as the setting says
    /// (`/docs/network/`), or it is a 404. Without it, a route is served
    /// at its path as written whatever the setting: what is not the API
    /// (`/metrics`, `/ready`, `/openapi.json`, files).
    pub fn follows_trailing_slash(mut self) -> Route {
        self.follows_slash = true;
        self
    }

    /// The route as the application mounts it under `slash`: its path in
    /// that form when it follows the setting, and a path with a tail that
    /// refuses (404) a request in the other form.
    pub fn mounted(&self, slash: crate::TrailingSlash) -> Route {
        if !self.follows_slash {
            return self.clone();
        }
        if self.prefix().is_none() {
            return Route {
                path: slash.apply(&self.path),
                ..self.clone()
            };
        }
        let handler = self.handler.clone();
        Route {
            handler: Arc::new(
                move |call: RouteCall| match slash.fits(&call.request.path) {
                    true => handler(call),
                    false => Box::pin(async { Answer::new(404) }),
                },
            ),
            ..self.clone()
        }
    }
}
