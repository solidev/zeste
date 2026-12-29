//! The `lib.rs` of a domain, extended.

use super::*;

/// The models crate `zeste add domain` writes is given its first models:
/// below its doc, re-exported, listed in `schema()`.
#[test]
fn a_domain_with_no_model_yet() {
    let dir = std::env::temp_dir().join(format!("zeste-lib-file-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let lib = dir.join("lib.rs");
    let written = crate::templates::layer_lib("shop", "models");
    std::fs::write(&lib, &written).unwrap();
    let modules = [
        ("item".to_owned(), "Item".to_owned()),
        ("price".to_owned(), "Price".to_owned()),
    ];
    extend_lib(&lib, &modules).unwrap();
    let source = std::fs::read_to_string(&lib).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        source.starts_with(
            "//! shop: the models.\n\nmod item;\nmod price;\npub use item::*;\npub use price::*;\n\n///"
        ),
        "{source}"
    );
    assert!(source.contains("Table::of::<Item>()"), "{source}");
    assert!(source.contains("Table::of::<Price>()"), "{source}");
}
