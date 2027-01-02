//! What the tool writes, compiled into it.
//!
//! The texts are files under the crate's `templates/` folder, read by
//! `include_str!` when the tool is built: a file whose content is a file the
//! tool writes reads as that file, highlighted as such by an editor.
//!
//! A text with blanks is a format string, filled by `format!`:
//! `{name}` is a blank (`{title:?}` one written as Rust's `Debug` shows it),
//! `{{` and `}}` are braces. A blank without its argument, or an argument
//! without its blank, does not compile: a template and the code that fills
//! it cannot disagree. A text without blanks is used as it is, its braces
//! single.
//!
//! What is written line by line (a model's fields, a serializer's) is built
//! around those texts, in Rust: each a function of what it needs, no
//! template engine.
//!
//! - `new.rs`: `zeste new`'s files (the workspace, the application's crate);
//! - `domain.rs`: a layer's crate, the line `app()` gets for it, a model;
//! - `resource.rs`: a resource's folder;
//!
//! Here, what both a model and a resource say: a model's name in words.

mod domain;
mod new;
mod resource;

pub use domain::{
    BASE_HTML, EMPTY_INDEX, SITE_FN, UNMOUNTED, app_line, layer_lib, layer_manifest, model,
    shared_dependencies,
};
pub use new::{
    APP_TEST, GITIGNORE, app_lib, app_main, app_manifest, app_serve, docker_compose, env, readme,
    workspace,
};
pub use resource::Resource;

/// A model's name in words, with its article: `A train`, `An author`.
fn described(model: &str) -> String {
    let words = crate::names::snake(model).replace('_', " ");
    let article = match words.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "An",
        _ => "A",
    };
    format!("{article} {words}")
}

/// The same, in a sentence: `a train`, `an author`.
fn described_lower(model: &str) -> String {
    let words = described(model);
    match words.strip_prefix("An ") {
        Some(rest) => format!("an {rest}"),
        None => format!("a {}", &words[2..]),
    }
}

#[cfg(test)]
mod tests;
