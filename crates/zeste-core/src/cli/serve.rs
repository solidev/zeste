//! `serve`: what a server is given ([`Serve`]), the server an application
//! may put in zeste's place ([`Cli::serve`]), and zeste's own
//! ([`serve_default`]), on actix-web or axum as zeste is built.

use zeste_api::{Application, Databases};
use zeste_db::{Cluster, Db};

use super::database::Found;
use super::{Cli, LocalFuture, Options, Result, of_database};

/// What `serve` is given: the database, connected, and where to listen.
pub struct Serve {
    /// The database `--database` or `DATABASE_URL` names, connected: the
    /// primary.
    pub db: Db,
    /// The databases the requests are served with: the primary and the
    /// replicas of `DATABASE_REPLICA_URLS` (comma-separated), if any.
    /// `app.state_with(serve.databases)`.
    pub databases: Databases,
    /// `BIND`, or `--bind ADDR`; `127.0.0.1:8080` by default.
    pub bind: String,
    /// The address of the database, as it was given.
    pub database_url: String,
}

/// The default listening address.
pub const BIND: &str = "127.0.0.1:8080";

/// A server in zeste's place, as [`Cli::serve`] is given it: run by
/// `serve` once the database is connected.
pub(super) trait Server {
    fn run<'a>(
        &'a self,
        app: &'a Application,
        serve: Serve,
    ) -> LocalFuture<'a, std::io::Result<()>>;
}

/// A server as an async function of the application and [`Serve`].
struct ServerFn<F>(F);

impl<F> Server for ServerFn<F>
where
    F: AsyncFn(&Application, Serve) -> std::io::Result<()>,
{
    fn run<'a>(
        &'a self,
        app: &'a Application,
        serve: Serve,
    ) -> LocalFuture<'a, std::io::Result<()>> {
        Box::pin((self.0)(app, serve))
    }
}

impl Cli {
    /// What `serve` runs, in place of zeste's server: for middleware,
    /// several listeners, a shutdown that waits. The command, its options
    /// and its place in the usage stay zeste's.
    pub fn serve<F>(mut self, serve: F) -> Cli
    where
        F: AsyncFn(&Application, Serve) -> std::io::Result<()> + 'static,
    {
        self.server = Some(Box::new(ServerFn(serve)));
        self
    }

    /// `serve [--bind ADDR]`: the database connected, what is wrong with
    /// it said, then the application's server, or zeste's.
    pub(super) async fn listen(&self, mut options: Options) -> Result {
        let bind = options
            .take("--bind")
            .or_else(|| std::env::var("BIND").ok())
            .unwrap_or_else(|| BIND.to_owned());
        let database_url = options.database()?;
        options.nothing_else()?;
        let db = Db::connect(&database_url)?;
        let serve = Serve {
            databases: Databases::of(replicas(Cluster::new(db.clone()))?),
            db,
            bind,
            database_url,
        };
        // Said before listening, not by the first request. The server
        // starts all the same: a database may come back, and the
        // migrations be applied by another process. Before an
        // application's own server, the migrations not applied are left
        // to `serve_default`: after those it applies before calling it.
        let found = Found::of(&serve.db, &here(&self.app)).await;
        say(found.others);
        match &self.server {
            Some(server) => server.run(&self.app, serve).await?,
            None => {
                say(found.pending);
                routes(&self.app, serve).await?;
            }
        }
        Ok(())
    }
}

/// The environment's replicas of the default database: `DATABASE_REPLICA_URLS`,
/// comma-separated, each connected (lazily, as the primary).
pub const REPLICAS: &str = "DATABASE_REPLICA_URLS";

fn replicas(cluster: Cluster) -> Result<Cluster> {
    match std::env::var(REPLICAS) {
        Ok(urls) => with_replicas(cluster, &urls),
        Err(_) => Ok(cluster),
    }
}

/// `cluster` with the replicas of `urls` (comma-separated).
pub(super) fn with_replicas(mut cluster: Cluster, urls: &str) -> Result<Cluster> {
    for url in urls.split(',').map(str::trim).filter(|u| !u.is_empty()) {
        let replica = Db::connect(url).map_err(|e| format!("{REPLICAS}: {e}"))?;
        cluster = cluster.replica(replica);
    }
    if cluster.replica_count() > 0 {
        let count = cluster.replica_count();
        tracing::info!(target: "zeste::serve", "reading on {count} replica(s) ({REPLICAS})");
    }
    Ok(cluster)
}

/// The problems of the database, logged and printed.
fn say(problems: impl IntoIterator<Item = String>) {
    for problem in problems {
        tracing::error!(target: "zeste::serve", "{problem}");
        eprintln!("{problem}");
    }
}

/// The domains of the default database.
fn here(app: &Application) -> Vec<zeste_db::migrations::Domain> {
    of_database(app.migrations(), zeste_query::DEFAULT_DATABASE).unwrap_or_default()
}

/// zeste's server, called by an application's own `serve`: it first says
/// the migrations not applied, if any (a `serve` that migrates at start
/// calls it after `migrate`, and nothing is said), then serves the
/// application's routes, on the framework it is built with (actix-web
/// when it is built with both).
pub async fn serve_default(app: &Application, serve: Serve) -> std::io::Result<()> {
    say(Found::of(&serve.db, &here(app)).await.pending);
    routes(app, serve).await
}

/// The application's routes served, on actix-web or axum.
async fn routes(app: &Application, serve: Serve) -> std::io::Result<()> {
    #[cfg(feature = "actix")]
    {
        use actix_web::{App, HttpServer, web};

        let state = app.state_with(serve.databases);
        let app = std::sync::Arc::new(app.clone());
        println!(
            "{} (actix-web) listening on http://{}",
            app.title(),
            serve.bind
        );
        HttpServer::new(move || {
            let app = app.clone();
            App::new()
                .wrap(app.actix_cors())
                .app_data(web::Data::new(state.clone()))
                .configure(move |cfg| app.configure(cfg))
        })
        .bind(&serve.bind)?
        .run()
        .await
    }
    #[cfg(all(feature = "axum", not(feature = "actix")))]
    {
        let listener = tokio::net::TcpListener::bind(&serve.bind).await?;
        println!("{} (axum) listening on http://{}", app.title(), serve.bind);
        let router = app.router(app.state_with(serve.databases));
        // The client's address, for the hooks that read it (the audit log).
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
    }
    #[cfg(not(any(feature = "actix", feature = "axum")))]
    {
        let _ = (app, serve);
        Err(std::io::Error::other(
            "built without a web framework: enable zeste's `actix` or `axum` feature",
        ))
    }
}
