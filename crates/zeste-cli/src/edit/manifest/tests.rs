//! The workspace's manifest edited: a feature turned on however the
//! dependency is written, a shared dependency added once.

use std::path::PathBuf;

use super::*;

fn written(test: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zeste-manifest-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Cargo.toml");
    std::fs::write(&path, text).unwrap();
    path
}

/// The manifest once edited; its folder is removed.
fn read(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap();
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    text
}

#[test]
fn a_version_alone_takes_a_feature() {
    let path = written("version", "[workspace.dependencies]\nzeste = \"0.0.1\"\n");
    add_workspace_feature(&path, "zeste", "decimal").unwrap();
    add_workspace_feature(&path, "zeste", "vector").unwrap();
    add_workspace_feature(&path, "zeste", "decimal").unwrap();
    assert_eq!(
        read(&path),
        "[workspace.dependencies]\n\
         zeste = { version = \"0.0.1\", features = [\"decimal\", \"vector\"] }\n"
    );
}

#[test]
fn a_table_takes_a_feature() {
    let path = written(
        "table",
        "[workspace.dependencies]\nzeste = { path = \"../zeste\", features = [\"i18n\"] }\n",
    );
    add_workspace_feature(&path, "zeste", "decimal").unwrap();
    assert_eq!(
        read(&path),
        "[workspace.dependencies]\n\
         zeste = { path = \"../zeste\", features = [\"i18n\", \"decimal\"] }\n"
    );
    let path = written(
        "section",
        "[workspace.dependencies.zeste]\nversion = \"0.0.1\"\n",
    );
    add_workspace_feature(&path, "zeste", "decimal").unwrap();
    assert_eq!(
        read(&path),
        "[workspace.dependencies.zeste]\nversion = \"0.0.1\"\nfeatures = [\"decimal\"]\n"
    );
}

#[test]
fn a_shared_dependency_is_added_once() {
    let path = written(
        "shared",
        "[workspace.dependencies]\nzeste = \"0.0.1\"\n\n[profile.dev]\ndebug = 1\n",
    );
    assert!(share_dependency(&path, "serde").unwrap());
    assert!(!share_dependency(&path, "serde").unwrap());
    assert_eq!(
        read(&path),
        "[workspace.dependencies]\nzeste = \"0.0.1\"\n\
         serde = { version = \"1\", features = [\"derive\"] }\n\n[profile.dev]\ndebug = 1\n"
    );
}
