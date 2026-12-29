//! The plugin's application of development: an application with the
//! plugin installed, whose command line makes the plugin's migrations, in
//! the crate's `migrations/` folder.
//!
//! ```text
//! cargo run -p zeste-plugin-example --example app -- make
//! cargo run -p zeste-plugin-example --example app -- check
//! ```

// ANCHOR: app
use zeste_plugin_example::Visits;

fn main() -> std::process::ExitCode {
    zeste::cli::main(zeste::Application::new("Visits", "1").with(Visits::new()))
}
// ANCHOR_END: app
