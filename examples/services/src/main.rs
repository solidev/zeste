//! The command line.
//!
//! ```text
//! cargo run -p services -- migrate
//! cargo run -p services -- createsuperuser
//! cargo run -p services -- serve
//! cargo run -p services -- jobs-work     # another process: the jobs
//! ```

fn main() -> std::process::ExitCode {
    zeste::cli::main(services::app())
}
