//! The application's commands: zeste's (`zeste help-app` lists them).

fn main() -> std::process::ExitCode {
    zeste::cli::main(app::app())
}
