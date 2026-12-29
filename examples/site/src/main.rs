//! The command line: `cargo run -p site -- help`.

fn main() -> std::process::ExitCode {
    zeste::cli::main(site::app())
}
