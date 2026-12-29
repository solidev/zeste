//! The crate's own models and its tables (`zeste_auth`) as an
//! application: `cargo run -p zeste-auth --example models -- make` writes
//! their migrations.

fn main() -> std::process::ExitCode {
    zeste::cli::main(
        zeste::Application::new("zeste-auth", env!("CARGO_PKG_VERSION"))
            .models(zeste_auth::models::migrations())
            .models(zeste_auth::migrations()),
    )
}
