//! `zeste`: see the crate's documentation.

fn main() -> std::process::ExitCode {
    zeste_cli::main(std::env::args_os().skip(1))
}
