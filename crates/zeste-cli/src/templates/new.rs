//! What `zeste new` writes: the workspace's files and the application's
//! crate, from `templates/new/`. Called by `new.rs`, once per project.

use crate::{ServeWith, Web};

/// The workspace's `Cargo.toml`, with `zeste`'s line.
pub fn workspace(zeste: &str) -> String {
    format!(
        include_str!("../../templates/new/workspace.toml"),
        zeste = zeste
    )
}

/// The application's `Cargo.toml`: zeste with the web framework's feature,
/// and the framework itself when the application serves on its own.
pub fn app_manifest(web: Web, serve: ServeWith) -> String {
    let feature = web.feature();
    let own = match (serve, web) {
        (ServeWith::Zeste, _) => "",
        (ServeWith::Own, Web::Axum) => include_str!("../../templates/new/serve-axum.toml"),
        (ServeWith::Own, Web::Actix) => include_str!("../../templates/new/serve-actix.toml"),
    };
    format!(
        include_str!("../../templates/new/app-manifest.toml"),
        feature = feature,
        own = own
    )
}

/// The application's `lib.rs`: `app()`, its title in the OpenAPI document.
pub fn app_lib(title: &str) -> String {
    format!(
        include_str!("../../templates/new/app-lib.rs"),
        title = title
    )
}

/// The application's `main.rs`: zeste's commands, with its own server for
/// `--serve own`.
pub fn app_main(serve: ServeWith) -> String {
    match serve {
        ServeWith::Zeste => include_str!("../../templates/new/main.rs"),
        ServeWith::Own => include_str!("../../templates/new/main-own.rs"),
    }
    .to_owned()
}

/// The application's own server (`--serve own`), for its web framework.
pub fn app_serve(web: Web) -> String {
    match web {
        Web::Axum => include_str!("../../templates/new/serve-axum.rs"),
        Web::Actix => include_str!("../../templates/new/serve-actix.rs"),
    }
    .to_owned()
}

/// The application's first test: `check`'s checks, the migrations on a
/// database, the API answering.
pub const APP_TEST: &str = include_str!("../../templates/new/schema-test.rs");

/// The PostgreSQL of `docker compose`: its user, password and database all
/// `name`.
pub fn docker_compose(name: &str) -> String {
    format!(
        include_str!("../../templates/new/docker-compose.yml"),
        name = name
    )
}

/// `.env` (and `.env.example`): the database of `docker-compose.yml`, the
/// address to serve on, the tests' database.
pub fn env(name: &str) -> String {
    format!(include_str!("../../templates/new/env"), name = name)
}

/// `.gitignore`: the build, `.env`, insta's pending snapshots.
pub const GITIGNORE: &str = include_str!("../../templates/new/gitignore");

/// `README.md`: how to run it, check it, grow it.
pub fn readme(title: &str) -> String {
    format!(include_str!("../../templates/new/README.md"), title = title)
}
