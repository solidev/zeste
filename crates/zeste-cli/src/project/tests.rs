use super::*;

#[test]
fn env_files() {
    let env = parse_env(
        "# comment\nDATABASE_URL=postgres://a@b/c\nexport BIND=\"127.0.0.1:1\"\nX='y z'\nY=1 # note\n\n",
    );
    assert_eq!(
        env,
        [
            ("DATABASE_URL".into(), "postgres://a@b/c".into()),
            ("BIND".into(), "127.0.0.1:1".into()),
            ("X".into(), "y z".into()),
            ("Y".into(), "1".into()),
        ]
    );
}

#[test]
fn relative_paths() {
    assert_eq!(
        relative(Path::new("/p/app"), Path::new("/p/crates/a/a-models")),
        PathBuf::from("../crates/a/a-models")
    );
    assert_eq!(
        relative(
            Path::new("/p/crates/a/a-api"),
            Path::new("/p/crates/a/a-models")
        ),
        PathBuf::from("../a-models")
    );
}

/// A models crate that calls `domain!` without its index gets it, with the
/// migrations its folder has; another crate is left alone.
#[test]
fn missing_indexes_are_written() {
    let root = std::env::temp_dir().join(format!("zeste-indexes-{}", std::process::id()));
    let project = Project {
        root: root.clone(),
        app: "app".into(),
        crates: root.join("crates"),
    };
    for (domain, lib) in [
        ("shop", "zeste::migrations::domain!(\"shop\", schema())"),
        (
            "library",
            "zeste::migrations::domain!(\"library\", schema())",
        ),
        ("plain", "pub struct Plain;"),
    ] {
        let dir = project.layer_dir(domain, "models");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "").unwrap();
        std::fs::write(dir.join("src/lib.rs"), lib).unwrap();
    }
    let library = project.layer_dir("library", "models").join("migrations");
    std::fs::create_dir_all(&library).unwrap();
    std::fs::write(library.join("0001_initial.sql"), "SELECT 1;\n").unwrap();

    let index = |domain: &str| format!("crates/{domain}/{domain}-models/migrations/embedded.rs");
    let written = project.write_missing_indexes().unwrap();
    assert_eq!(
        written,
        [index("library"), index("shop")].map(PathBuf::from)
    );
    let text = |domain: &str| std::fs::read_to_string(root.join(index(domain))).unwrap();
    assert!(
        text("library").contains("0001_initial"),
        "{}",
        text("library")
    );
    assert_eq!(text("shop"), crate::templates::EMPTY_INDEX);
    assert!(project.write_missing_indexes().unwrap().is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}
