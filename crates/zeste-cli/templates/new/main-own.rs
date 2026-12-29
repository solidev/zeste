//! The application's commands: zeste's (`zeste help-app` lists them), with
//! a server of the application's own.

mod serve;

fn main() -> std::process::ExitCode {
    zeste::cli::Cli::new(app::app()).serve(serve::serve).main()
}
