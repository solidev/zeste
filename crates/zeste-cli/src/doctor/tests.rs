//! doctor's unit tests.

use super::*;

#[test]
fn a_layer_above_is_told_with_its_article() {
    let package = serde_json::json!({
        "dependencies": [{ "name": "shop-api", "kind": null }]
    });
    assert_eq!(
        dependency_problems(&package, "shop-ops", "ops"),
        [
            "shop-ops depends on shop-api: an ops crate does not depend on an api \
          crate (the book, Crates)"
        ]
    );
}

/// A model of another crate's table is not asked for in `schema()`, but to
/// be given to the domain.
#[test]
fn a_model_elsewhere_is_given_to_the_domain() {
    let src = std::env::temp_dir().join(format!("zeste-doctor-{}", std::process::id()));
    std::fs::create_dir_all(&src).unwrap();
    let models = "#[derive(Debug, Clone, zeste::Model)]
        #[model(table = \"article_article\", elsewhere)]
        pub(crate) struct ArticleKey { id: ArticleKeyId }
        #[derive(zeste::Model)]
        #[model(table = \"t\")]
        pub struct Tag { pub id: TagId }";
    std::fs::write(src.join("links.rs"), models).unwrap();
    let problems = |given: &str| {
        let lib = format!(
            "pub fn schema() -> Vec<Table> {{ vec![Table::of::<links::Tag>()] }}
             pub fn migrations() -> Domain {{ domain!(\"tag\", schema()){given} }}"
        );
        std::fs::write(src.join("lib.rs"), lib).unwrap();
        unlisted_models("tag-models", &src)
    };
    assert_eq!(
        problems(""),
        [
            "tag-models: `ArticleKey` is another crate's table and is not given to the domain: \
          `zeste check` does not compare it (`domain!(..).elsewhere::<ArticleKey>()`)"
        ]
    );
    assert!(problems(".elsewhere::<links::ArticleKey>()").is_empty());
    std::fs::remove_dir_all(&src).unwrap();
}

/// A crate that `app()` is not given: reported, unless its manifest says
/// that it is on purpose.
#[test]
fn a_crate_out_on_purpose() {
    let root = std::env::temp_dir().join(format!("zeste-mounted-{}", std::process::id()));
    std::fs::create_dir_all(root.join("app/src")).unwrap();
    std::fs::write(root.join("app/Cargo.toml"), "[package]\nname = \"app\"\n").unwrap();
    let app = "pub fn app() -> Application { Application::new(\"t\", \"1\") }";
    std::fs::write(root.join("app/src/lib.rs"), app).unwrap();
    let project = Project {
        root: root.clone(),
        app: "app".into(),
        crates: root.join("crates"),
    };
    let package = |mounted: Value| {
        serde_json::json!({
            "name": "legacy-models",
            "metadata": { "zeste": { "mounted": mounted } }
        })
    };
    let (out, on) = (package(false.into()), package(Value::Null));
    assert!(mount_problems(&project, &[&out]).unwrap().is_empty());
    assert_eq!(
        mount_problems(&project, &[&on]).unwrap(),
        [
            "legacy-models is not in app(): its tables are never migrated \
          (`.models(legacy_models::migrations())`; out on purpose, `mounted = false` in its \
          manifest's [package.metadata.zeste])"
        ]
    );
    std::fs::remove_dir_all(&root).unwrap();
}
