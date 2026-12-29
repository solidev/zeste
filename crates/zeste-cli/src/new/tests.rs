//! The line of a new project's manifest that says where zeste is.

use clap::Parser;

use super::*;

/// `zeste new`'s arguments alone, read as the tool reads them.
#[derive(Parser)]
struct Line {
    #[command(flatten)]
    new: NewArgs,
}

fn dependency(options: &[&str]) -> Result<String> {
    let line = ["new", "library"].iter().chain(options);
    zeste_dependency(&Line::parse_from(line).new)
}

#[test]
fn a_project_depends_on_the_tools_own_version() {
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(dependency(&[]).unwrap(), format!("zeste = \"{version}\""));
}

#[test]
fn or_on_a_checkout_or_a_repository() {
    let checkout = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let by_path = dependency(&["--zeste", checkout]).unwrap();
    assert!(by_path.starts_with("zeste = { path = \"/"), "{by_path}");
    assert!(by_path.ends_with("/crates/zeste\" }"), "{by_path}");
    let by_git = dependency(&["--zeste-git", "https://example.org/zeste"]).unwrap();
    assert_eq!(by_git, "zeste = { git = \"https://example.org/zeste\" }");
}

#[test]
fn a_folder_that_is_not_a_checkout_is_refused() {
    let refused = dependency(&["--zeste", "/nowhere"]).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "no zeste checkout at /nowhere: --zeste takes the folder of zeste's workspace"
    );
}
