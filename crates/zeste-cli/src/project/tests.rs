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
