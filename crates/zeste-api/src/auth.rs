//! Who is making the request.
//!
//! zeste does not decide how users authenticate: the application provides an
//! [`Authenticate`] that turns the `Authorization` header into an
//! [`Identity`]. What permissions need to know about a user is fixed here.

use std::any::Any;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use zeste_db::locks::Held as _;

use zeste_db::{Db, Position};
use zeste_query::Table;

use crate::call::Around;
use crate::databases::{Databases, Reads};
use crate::error::ApiError;
use crate::files::Upload;
use crate::params::QueryParams;
use crate::plugin::Services;

/// What permission rules look at. The application's own user model carries
/// the rest and is loaded where it is needed.
#[derive(Debug, Clone, Default)]
pub struct Identity {
    /// The user's key: an integer or a UUID, as the user model has it
    /// (`identity.id.key::<UserId>()` gives it typed).
    pub id: zeste_query::UserKey,
    /// A superuser: every rule that names `superuser` lets them in.
    pub is_superuser: bool,
    /// A member of the staff: every rule that names `staff` lets them in.
    pub is_staff: bool,
    /// Slugs of the groups the user belongs to at the time of the request.
    pub groups: Vec<String>,
    /// The keys of the same groups: what the grants of objects name
    /// (`granted`, [`zeste_query::HasGrants`]).
    pub group_ids: zeste_query::GroupKeys,
    /// What the application's `Authenticate` knows about the user beyond
    /// that (the structures they belong to, say), for its own resources to
    /// read back with [`Identity::data`].
    pub data: Option<Arc<dyn Any + Send + Sync>>,
    /// What the credential limits the user to, beside their rules: a
    /// token made read-only or for some paths
    /// ([`Scope`](crate::scope::Scope)); none for a full credential.
    pub scope: Option<Arc<crate::scope::Scope>>,
}

/// Who a grant of an object is for: the user, their groups by key.
impl zeste_query::Grantee for Identity {
    fn user_key(&self) -> Option<zeste_query::UserKey> {
        Some(self.id)
    }

    fn group_keys(&self) -> &zeste_query::GroupKeys {
        &self.group_ids
    }

    fn is_superuser(&self) -> bool {
        self.is_superuser
    }
}

impl Identity {
    /// The application data of type `T`, if the identity carries one.
    pub fn data<T: Any + Send + Sync>(&self) -> Option<&T> {
        self.data.as_deref()?.downcast_ref()
    }

    /// Attaches application data.
    pub fn with_data<T: Any + Send + Sync>(mut self, data: T) -> Self {
        self.data = Some(Arc::new(data));
        self
    }
}

/// The header a write answers with, and a client sends back with the reads
/// that must see that write: a position in the database's log.
pub const POSITION_HEADER: &str = "x-db-position";

/// A future boxed, `Send`: what the traits whose methods are asynchronous
/// return.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Turns the `Authorization` header into an identity.
///
/// - no header, or one this scheme does not handle: `Ok(None)` (anonymous);
/// - credentials that are present but wrong: `Err(ApiError::Unauthorized)`.
pub trait Authenticate: Send + Sync + 'static {
    /// The identity `authorization` (the `Authorization` header) names,
    /// checked against the database.
    fn authenticate<'a>(
        &'a self,
        db: &'a Db,
        authorization: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<Identity>, ApiError>>;

    /// Is the identity read from the primary, even for a request that
    /// reads a replica? `true` for one that keeps identities: one built
    /// from a replica late on a write would be kept with old groups.
    fn wants_primary(&self) -> bool {
        false
    }
}

/// A user a test creates (`t.user("alice").staff().create()`, in
/// `zeste::testing`): what [`TestUsers`] writes.
#[derive(Debug, Clone, Default)]
pub struct NewUser {
    /// The name the user signs in with.
    pub username: String,
    /// Their email address, when they have one.
    pub email: Option<String>,
    /// Hashed as the sign-in checks it; none: the user cannot sign in
    /// with a password.
    pub password: Option<String>,
    /// A member of the staff.
    pub is_staff: bool,
    /// A superuser.
    pub is_superuser: bool,
    /// `false`: the user is created inactive.
    pub is_active: bool,
    /// The slugs of the groups they belong to.
    pub groups: Vec<String>,
}

/// What creates the users of the tests, in the application's user model:
/// a service of the plugin that knows it (`zeste_auth::Auth`), read by
/// `zeste::testing`.
pub trait CreateUsers: Send + Sync + 'static {
    /// Inserts the user (and their groups); gives who they are, as a
    /// request signed in as them sees it.
    fn create<'a>(
        &'a self,
        db: &'a Db,
        user: &'a NewUser,
    ) -> BoxFuture<'a, Result<Identity, ApiError>>;
}

/// The service a plugin gives to create users ([`CreateUsers`]).
#[derive(Clone)]
pub struct TestUsers(pub Arc<dyn CreateUsers>);

/// Where a sign-in plugin's routes are (zeste-auth's `/auth/token`,
/// `/auth/logout`), as it declares them, before the application's
/// trailing slash: what the test client's `sign_in` and `logout` call.
#[derive(Debug, Clone)]
pub struct SignInRoutes {
    /// Where a user signs in (`/auth/token`).
    pub token: String,
    /// None when signing out is not there.
    pub logout: Option<String>,
}

/// Every request is anonymous.
pub struct NoAuth;

impl Authenticate for NoAuth {
    fn authenticate<'a>(
        &'a self,
        _: &'a Db,
        _: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<Identity>, ApiError>> {
        Box::pin(async { Ok(None) })
    }
}

/// What a request carries besides its parameters.
#[derive(Clone)]
pub struct Ctx {
    /// The database this request works on: the primary for a request that
    /// writes, a replica when there is one for a request that only reads.
    /// Inside a write of the pipeline, the write's transaction.
    pub db: Db,
    /// The user who sent the request; `None` for an anonymous one.
    pub user: Option<Identity>,
    /// The query parameters of the request: for the few things that depend
    /// on them outside the filters (a mode's query, a computed field).
    pub params: QueryParams,
    /// The action this request runs (`list`, `retrieve`, `create`,
    /// `update`, `partial_update`, `destroy`, or an `#[action]`'s name),
    /// once the resource knows it: see [`Ctx::action`].
    pub(crate) action: Option<&'static str>,
    /// Every database of the application, and how this request reads them.
    pub(crate) databases: Databases,
    pub(crate) reads: Reads,
    /// Every table of the application.
    pub(crate) tables: Arc<[Table]>,
    /// What the plugins and the application share between requests.
    pub services: Services,
    /// The body is a form (`multipart/form-data`): its values are text.
    pub(crate) form: bool,
    /// The files the request sent, once stored: see [`Ctx::upload`].
    pub(crate) uploads: Arc<std::sync::Mutex<Vec<Upload>>>,
    /// The typed parameters read from `params`: see [`Ctx::parameters`].
    pub(crate) parameters: Arc<crate::parameters::Slots>,
    /// The parents of a nested route, once seen: see [`Ctx::parents`].
    #[cfg(feature = "nested-routes")]
    pub(crate) within: Option<Arc<crate::nesting::Within>>,
    /// What an action keeps for the pipeline to answer instead of its
    /// JSON: an `sse` action's stream, a file ([`crate::kept`]).
    pub(crate) kept: Arc<std::sync::Mutex<crate::kept::Kept>>,
    /// The request's preferred languages, by their places in the list
    /// (`[workspace.metadata.zeste] languages`): see [`Ctx::langs`].
    #[cfg(feature = "i18n")]
    pub(crate) langs: Arc<[usize]>,
}

/// A request's language, for a translation (`tr!(ctx, "…")`): its first
/// preferred one, the master until something sets them.
impl zeste_query::translate::HasLanguage for Ctx {
    fn language_index(&self) -> usize {
        #[cfg(feature = "i18n")]
        return self.langs.first().copied().unwrap_or(0);
        #[cfg(not(feature = "i18n"))]
        0
    }

    fn translations(&self) -> Option<&'static zeste_query::translate::library::Libraries> {
        let known = self.services.get::<crate::app::Translations>()?;
        known.libraries
    }

    fn language_code(&self) -> &'static str {
        #[cfg(feature = "i18n")]
        {
            let codes = self.services.get::<crate::langs::RequestLanguages>();
            let codes = codes.map_or(&[][..], |languages| languages.codes);
            codes.get(self.language_index()).copied().unwrap_or("")
        }
        #[cfg(not(feature = "i18n"))]
        ""
    }
}

impl Ctx {
    /// A context on one database, outside any request: for a test, a
    /// command, a job.
    pub fn new(db: Db, user: Option<Identity>) -> Ctx {
        Ctx {
            databases: Databases::new(db.clone()),
            db,
            user,
            params: QueryParams::default(),
            action: None,
            reads: Reads::Primary,
            tables: Arc::from([]),
            services: Services::default(),
            form: false,
            uploads: Arc::default(),
            parameters: Arc::default(),
            #[cfg(feature = "nested-routes")]
            within: None,
            kept: Arc::default(),
            #[cfg(feature = "i18n")]
            langs: Arc::from([]),
        }
    }

    /// The request's preferred languages, the master last: what a
    /// translated field is read along (`article.title(ctx.langs())`, an
    /// output's `i18n = one`). The master alone until something sets
    /// them ([`Ctx::with_langs`]).
    #[cfg(feature = "i18n")]
    pub fn langs<L: zeste_query::i18n::Language>(&self) -> zeste_query::i18n::Langs<L> {
        zeste_query::i18n::Langs::new(self.langs.iter().filter_map(|at| L::ALL.get(*at).copied()))
    }

    /// The same context, its preferred languages `langs`.
    #[cfg(feature = "i18n")]
    pub fn with_langs<L: zeste_query::i18n::Language>(
        &self,
        langs: impl Into<zeste_query::i18n::Langs<L>>,
    ) -> Ctx {
        let langs: zeste_query::i18n::Langs<L> = langs.into();
        Ctx {
            langs: langs.indexes().collect(),
            ..self.clone()
        }
    }

    /// The same context, its preferred languages by their places in the
    /// application's list (the master's is `0`): what an API request's
    /// languages set ([`crate::langs`]).
    #[cfg(feature = "i18n")]
    pub fn with_lang_indexes(&self, langs: Vec<usize>) -> Ctx {
        Ctx {
            langs: langs.into(),
            ..self.clone()
        }
    }

    /// The preferred languages' places in the list, the master's (`0`)
    /// last: what an output's `i18n = one` reads.
    #[cfg(feature = "i18n")]
    #[doc(hidden)]
    /// The request's first language then the master (the master alone
    /// when it is the first): what an ordering by a translated name reads
    /// (`by(i18n(title))`), two columns an index serves.
    pub fn lang_order(&self) -> Vec<usize> {
        match self.lang_indexes().first() {
            Some(&first) if first != 0 => vec![first, 0],
            _ => vec![0],
        }
    }

    #[cfg(feature = "i18n")]
    #[doc(hidden)]
    pub fn lang_indexes(&self) -> Vec<usize> {
        let mut at: Vec<usize> = self.langs.iter().copied().filter(|at| *at != 0).collect();
        at.dedup();
        at.push(0);
        at
    }

    /// The same context, with these services: for a job or a test that
    /// uses a plugin's (`app.services()`).
    pub fn with_services(mut self, services: Services) -> Ctx {
        self.services = services;
        self
    }

    /// The service of type `T`, if the application has one.
    pub fn service<T: std::any::Any + Send + Sync>(&self) -> Option<&T> {
        self.services.get()
    }

    /// The same context, knowing these tables: see [`Ctx::tables`].
    pub fn with_tables(mut self, tables: Vec<Table>) -> Ctx {
        self.tables = tables.into();
        self
    }

    /// Every table of the application, whichever crate its model is in:
    /// what a deletion follows to find what depends on a row. Given by the
    /// application (`Application::tables`): a domain only knows its
    /// own.
    pub fn tables(&self) -> &[Table] {
        &self.tables
    }

    /// A file this request sent, by its key, once the input that holds it
    /// is read and the file stored: what a behaviour reads its content
    /// from (an image's size), without asking the storage.
    pub fn upload(&self, key: &str) -> Option<Upload> {
        self.uploads.held().iter().find(|u| u.key() == key).cloned()
    }

    /// The same context on `db`: inside a transaction an action opens
    /// (`tx.db()`), so that what it calls writes in it.
    pub fn with_db(&self, db: Db) -> Ctx {
        Ctx { db, ..self.clone() }
    }

    /// The same context for a request with these parameters.
    /// Its typed parameters are read again, from these.
    pub fn with_params(&self, params: &QueryParams) -> Ctx {
        Ctx {
            params: params.clone(),
            parameters: Arc::default(),
            ..self.clone()
        }
    }

    /// The action this request runs, as the resource's rules name it:
    /// `list`, `retrieve`, `create`, `update`, `partial_update`,
    /// `destroy`, or an `#[action]`'s name. `None` outside a resource's
    /// action (a job, a test's context, a plugin's route).
    ///
    /// For a mode's query that is not the same for every action: a real
    /// Django application's producers are listed only when related to the user's storages, but
    /// a retrieve also shows those related to no storage at all. A write
    /// reads its object through the same query, so a query that widens
    /// for `retrieve` only does not widen what can be changed.
    ///
    /// Unchecked: a name compared with it that no action has
    /// (`Some("lsit")`) never matches, and nothing says so. A resource's
    /// own code asks with [`action_is!`](crate::action_is), which refuses
    /// such a name when the code compiles; this is for code that works on
    /// any resource (a plugin, a log).
    pub fn action_unchecked(&self) -> Option<&'static str> {
        self.action
    }

    pub(crate) fn parameter_slots(&self) -> &crate::parameters::Slots {
        &self.parameters
    }

    /// The ordering the request asks for, as sent (`-name`, `id`), before
    /// the resource resolves it: for an application that orders by more
    /// than the resource's ordering (a tree's siblings).
    pub fn ordering(&self) -> Vec<String> {
        use crate::params::RawParams as _;
        self.params
            .get("ordering")
            .into_iter()
            .flat_map(|raw| raw.split(','))
            .map(str::trim)
            .filter(|term| !term.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// The names `fields` asks for, as sent and in their order (`id`,
    /// `client_details(type=GC)[name]`), split at the top level only: for
    /// an action whose answer is not a serializer's (a map's layer takes
    /// `fields=ar,pr`).
    pub fn fields(&self) -> Vec<String> {
        use crate::params::RawParams as _;
        let Some(raw) = self.params.get("fields") else {
            return Vec::new();
        };
        let (mut out, mut current, mut depth) = (Vec::new(), String::new(), 0i32);
        for c in raw.chars() {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                ',' if depth == 0 => {
                    out.push(std::mem::take(&mut current));
                    continue;
                }
                _ => {}
            }
            current.push(c);
        }
        out.push(current);
        out.into_iter()
            .map(|f| f.trim().to_owned())
            .filter(|f| !f.is_empty())
            .collect()
    }

    /// The same context, running `action`: what each of the resource's
    /// handlers does before its first query.
    pub fn with_action(&self, action: &'static str) -> Ctx {
        Ctx {
            action: Some(action),
            ..self.clone()
        }
    }

    /// Another database of the application, by its name, read as this
    /// request reads: its primary for a request that writes, a replica
    /// otherwise. A transaction of the request does not cover it.
    ///
    /// The position a client sends is the default database's: another
    /// database's replica is read without waiting for it, so a request
    /// may not see what an earlier one wrote there (read-your-writes holds
    /// for the default database only).
    pub async fn database(&self, name: &str) -> Result<Db, ApiError> {
        let cluster = self.databases.cluster(name)?;
        let db = match self.reads {
            Reads::Primary => cluster.primary().clone(),
            Reads::Replica(after) if name == zeste_query::DEFAULT_DATABASE => {
                cluster.reader(after).await
            }
            Reads::Replica(_) => cluster.reader(None).await,
        };
        Ok(self.with_our_locals(db))
    }

    /// `db` with the request's locals: its other databases tell the user too.
    fn with_our_locals(&self, db: Db) -> Db {
        match self.db.locals() {
            Some(locals) => db.with_locals(locals.clone()),
            None => db,
        }
    }

    /// The server of this request's database that is written: for the rare
    /// read that must not be late, in a request that otherwise reads a
    /// replica.
    pub fn primary(&self) -> Result<Db, ApiError> {
        let cluster = self.databases.cluster(zeste_query::DEFAULT_DATABASE)?;
        Ok(self.with_our_locals(cluster.primary().clone()))
    }
}

/// What the application shares between requests; the state both web
/// framework adapters expect.
#[derive(Clone)]
pub struct AppState {
    /// The primary of the default database.
    pub db: Db,
    /// Every database of the application, by name.
    pub databases: Databases,
    /// What turns a request's credentials into an identity: the application's
    /// authenticator, wrapped by its sign-in plugins.
    pub auth: Arc<dyn Authenticate>,
    /// Every table of the application: see [`Ctx::tables`].
    pub tables: Arc<[Table]>,
    /// What the plugins and the application share between requests.
    pub services: Services,
    /// The hooks around every resource call, outermost first.
    pub around: Arc<[Arc<dyn Around>]>,
}

/// What the adapters know of a request before it is served.
#[derive(Debug, Default, Clone, Copy)]
pub struct Incoming<'a> {
    /// The request's `Authorization` header.
    pub authorization: Option<&'a str>,
    /// The request may change something: anything but a GET.
    pub writes: bool,
    /// The position the client got from an earlier write
    /// ([`POSITION_HEADER`]).
    pub position: Option<&'a str>,
    /// Its method and path, when they are known: what a limited
    /// credential is checked against ([`Scope`](crate::scope::Scope)).
    pub target: Option<crate::scope::Target<'a>>,
}

impl AppState {
    /// The client's address of `request`, through the application's
    /// trusted proxies ([`Application::trusted_proxies`](crate::Application::trusted_proxies)).
    pub fn client_address(&self, request: &crate::Request) -> Option<std::net::IpAddr> {
        let trusted = self
            .services
            .get::<crate::throttle::TrustedProxies>()
            .map(|t| t.0.clone())
            .unwrap_or_default();
        request.client_address(&trusted)
    }

    /// The throttle of the application ([`crate::throttle`]): what a
    /// plugin counts its own requests with (zeste-auth's attempts).
    pub fn throttling(&self) -> Option<&crate::throttle::Throttling> {
        self.services.get()
    }

    /// A state with only its databases and its authenticator: what
    /// [`Application::state_with`](crate::Application::state_with) starts
    /// from, before the tables, the plugins and the services. Not public:
    /// a state without them deletes without following the keys, has no
    /// storage nor mailer, and no plugin's hooks.
    pub(crate) fn shared(databases: Databases, auth: Arc<dyn Authenticate>) -> Self {
        AppState {
            db: databases.default().primary().clone(),
            databases,
            auth,
            tables: Arc::from([]),
            services: Services::default(),
            around: Arc::from([]),
        }
    }

    /// Tells the application's tables, each domain's put together.
    pub(crate) fn with_tables(mut self, tables: Vec<Table>) -> Self {
        self.tables = tables.into();
        self
    }

    /// A context on the primary, from an `Authorization` header: for code
    /// that calls the pipeline itself.
    pub async fn ctx(&self, authorization: Option<&str>) -> Result<Ctx, ApiError> {
        self.enter(Incoming {
            authorization,
            writes: true,
            position: None,
            target: None,
        })
        .await
    }

    /// The context of one request: who makes it, and where it reads.
    ///
    /// A request that writes works on the primary. One that only reads goes
    /// to a replica, unless it follows a write the replica has not
    /// received yet: a write of this user that this process served, or the
    /// one whose position the client sends back.
    pub async fn enter(&self, request: Incoming<'_>) -> Result<Ctx, ApiError> {
        let cluster = self.databases.default();
        let sent = request.position.and_then(Position::parse);
        if request.writes || !cluster.has_replicas() {
            let db = cluster.primary().clone();
            let user = self.auth.authenticate(&db, request.authorization).await?;
            check_scope(user.as_ref(), &request)?;
            let db = self.told(db, user.as_ref());
            return Ok(Ctx {
                db,
                user,
                params: QueryParams::default(),
                action: None,
                databases: self.databases.clone(),
                reads: match request.writes {
                    true => Reads::Primary,
                    false => Reads::Replica(sent),
                },
                tables: self.tables.clone(),
                services: self.services.clone(),
                form: false,
                uploads: Arc::default(),
                parameters: Arc::default(),
                #[cfg(feature = "nested-routes")]
                within: None,
                kept: Arc::default(),
                #[cfg(feature = "i18n")]
                langs: Arc::from([]),
            });
        }
        // Who it is can be read late (but by an authenticator that keeps
        // identities); what they then read cannot.
        let who = match self.auth.wants_primary() {
            true => cluster.primary().clone(),
            false => cluster.reader(sent).await,
        };
        let user = self.auth.authenticate(&who, request.authorization).await?;
        check_scope(user.as_ref(), &request)?;
        let wrote = user.as_ref().and_then(|u| self.databases.wrote(u.id));
        let after = sent.max(wrote);
        let db = self.told(cluster.reader(after).await, user.as_ref());
        // The replica has caught up with this user's write: forget it.
        if let (Some(wrote), true) = (wrote, db.is_read_only()) {
            self.databases.caught_up(wrote);
        }
        Ok(Ctx {
            db,
            user,
            params: QueryParams::default(),
            action: None,
            databases: self.databases.clone(),
            reads: Reads::Replica(after),
            tables: self.tables.clone(),
            services: self.services.clone(),
            form: false,
            uploads: Arc::default(),
            parameters: Arc::default(),
            #[cfg(feature = "nested-routes")]
            within: None,
            kept: Arc::default(),
            #[cfg(feature = "i18n")]
            langs: Arc::from([]),
        })
    }

    /// `db` told the request's user, when the application says what to
    /// tell ([`Application::locals`](crate::Application::locals)).
    fn told(&self, db: Db, user: Option<&Identity>) -> Db {
        match self.services.get::<crate::locals::RequestLocals>() {
            Some(locals) => db.with_locals(locals.of(user)),
            None => db,
        }
    }

    /// After a request that wrote: where the primary's log is now. The
    /// adapters send it to the client ([`POSITION_HEADER`]) and it is kept
    /// for the user's next reads. `None` without a replica: nothing can be
    /// late.
    pub async fn written(&self, ctx: &Ctx) -> Option<Position> {
        let cluster = self.databases.default();
        if !cluster.has_replicas() {
            return None;
        }
        let position = cluster.position().await.ok()?;
        if let Some(user) = &ctx.user {
            self.databases.record(user.id, position);
        }
        Some(position)
    }
}

/// A request outside its identity's scope: a 403, before anything else.
fn check_scope(user: Option<&Identity>, request: &Incoming<'_>) -> Result<(), ApiError> {
    match user.and_then(|u| u.scope.as_deref()) {
        Some(scope) if !scope.allows(request.target.as_ref()) => Err(ApiError::Forbidden),
        _ => Ok(()),
    }
}
