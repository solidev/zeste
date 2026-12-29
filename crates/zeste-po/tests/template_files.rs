//! A crate's templates, for `zeste messages` and a library's list: those of
//! `templates/`, and those beside the Rust under `src/` (by extension).

use std::path::Path;

use zeste_po::found;

/// Writes `text` at `dir/path`.
fn write(dir: &Path, path: &str, text: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn templates_beside_the_rust_are_read() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("template_files");
    let _ = std::fs::remove_dir_all(&dir);
    write(&dir, "src/lib.rs", "mod books;\n");
    write(&dir, "src/books/mod.rs", "pub struct BookList;\n");
    write(
        &dir,
        "src/books/list.html",
        "<h1>{{ tr!(page, \"Books\") }}</h1>\n",
    );
    write(
        &dir,
        "src/books/notes.md",
        "{{ tr!(page, \"Not a template\") }}\n",
    );
    write(&dir, "src/mail.jinja", "{{ tr!(page, \"Dear reader\") }}\n");
    write(&dir, "templates/base.html", "{{ tr!(page, \"Home\") }}\n");
    let files: Vec<String> = found::template_files(&dir)
        .iter()
        .map(|f| f.strip_prefix(&dir).unwrap().display().to_string())
        .collect();
    assert_eq!(
        files,
        [
            "src/books/list.html",
            "src/mail.jinja",
            "templates/base.html"
        ]
    );
    let pot = found::pot(&found::messages(&dir, &found::usual_sources(&dir)));
    for id in ["Books", "Dear reader", "Home"] {
        assert!(pot.contains(&format!("msgid \"{id}\"")), "{id}: {pot}");
    }
    assert!(!pot.contains("Not a template"), "{pot}");
}
