//! The plugin crates' commands, in each way to the command line.

#[cfg(feature = "diagram")]
#[test]
fn an_application_with_commands_of_its_own_keeps_the_plugins() {
    async fn nothing(_: crate::api::CommandInput) -> super::Result {
        Ok(())
    }
    let app = crate::Application::new("t", "1");
    let usage = super::Cli::new(app)
        .command("own", "its own", nothing)
        .usage();
    assert!(usage.contains("diagram"), "{usage}");
    assert!(usage.contains("own"), "{usage}");
}
