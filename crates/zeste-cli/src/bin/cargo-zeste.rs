//! `cargo zeste …`: cargo runs this binary as `cargo-zeste zeste …`. The
//! second argument is dropped and the rest is `zeste`'s.

fn main() -> std::process::ExitCode {
    zeste_cli::main(std::env::args_os().skip(2))
}
