//! The files read: every Rust file of `crates/*/src`.

use std::path::Path;

/// Their paths from `repo`, in order.
pub fn rust_files(repo: &Path) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for krate in entries(repo, "crates")? {
        let src = format!("{krate}/src");
        if repo.join(&src).is_dir() {
            walk(repo, &src, &mut out)?;
        }
    }
    Ok(out)
}

fn walk(repo: &Path, dir: &str, out: &mut Vec<String>) -> Result<(), String> {
    for path in entries(repo, dir)? {
        if repo.join(&path).is_dir() {
            walk(repo, &path, out)?;
        } else if path.ends_with(".rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// What a folder holds, each as a path from `repo`, sorted.
fn entries(repo: &Path, dir: &str) -> Result<Vec<String>, String> {
    let read = std::fs::read_dir(repo.join(dir)).map_err(|e| format!("{dir}: {e}"))?;
    let mut names: Vec<String> = read
        .flatten()
        .map(|entry| format!("{dir}/{}", entry.file_name().to_string_lossy()))
        .collect();
    names.sort();
    Ok(names)
}
