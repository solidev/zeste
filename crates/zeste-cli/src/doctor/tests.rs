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
