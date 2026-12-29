//! The railway's command line: zeste's commands, given the application.
//!
//! ```text
//! cargo run -p sample -- help
//! cargo run -p sample -- check
//! cargo run -p sample -- migrate        # DATABASE_URL, or --database URL
//! cargo run -p sample -- serve          # BIND, 127.0.0.1:8080 by default
//! ```

fn main() -> std::process::ExitCode {
    zeste::cli::main(sample::app())
}
