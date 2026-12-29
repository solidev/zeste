//! The command line: zeste's commands, given the application.
//!
//! ```text
//! cargo run -p hello -- help
//! cargo run -p hello -- make       # a migration, when the model changed
//! cargo run -p hello -- migrate    # DATABASE_URL, or --database URL
//! cargo run -p hello -- serve      # BIND, 127.0.0.1:8080 by default
//! ```

// ANCHOR: main
fn main() -> std::process::ExitCode {
    zeste::cli::main(hello::app())
}
// ANCHOR_END: main
