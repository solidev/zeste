//! What `zeste add domain|layer|model` writes: a layer's crate (its
//! manifest, its `lib.rs`, a models crate's empty index of migrations),
//! the line `app()` gets for it, and a model's struct. From
//! `templates/layer/` and `templates/model/`; called by `add.rs`, and by
//! `inspect` for the crates it creates.

use super::described;
use crate::names::{ident, krate};

/// A pages crate's first layout, `templates/base.html`.
pub const BASE_HTML: &str = include_str!("../../templates/layer/base.html");

/// The application's site, written when its first pages crate is added.
pub const SITE_FN: &str = include_str!("../../templates/layer/site-fn.rs");

/// What the manifest of a crate that `app()` is not given ends with.
pub const UNMOUNTED: &str = "
# Not given to `app()`, on purpose: `zeste doctor` does not ask for it.
[package.metadata.zeste]
mounted = false
";

/// The empty index of a folder of migrations: exactly what `make` writes
/// for a folder without any.
pub const EMPTY_INDEX: &str = include_str!("../../templates/layer/embedded.rs");

/// The crates a layer's manifest takes from the workspace, besides zeste:
/// the workspace gets them with the first layer that does.
pub fn shared_dependencies(layer: &str) -> &'static [&'static str] {
    match layer {
        "api" | "shared" => &["serde", "serde_json"],
        "pages" => &["serde"],
        _ => &[],
    }
}

/// A layer's `Cargo.toml`: zeste, serde for the layers that serialize (api,
/// shared), and the layers below it given as `deps` (name, path).
pub fn layer_manifest(domain: &str, layer: &str, deps: &[(String, String)]) -> String {
    let what = match layer {
        "models" => "the models",
        "shared" => "what other domains share of it",
        "ops" => "what it does",
        "pages" => "its pages",
        _ => "the resources",
    };
    let mut out = format!(
        include_str!("../../templates/layer/manifest.toml"),
        name = krate(domain, layer),
        domain = domain,
        what = what
    );
    if layer == "pages" {
        // Its templates are askama's, derived here: the crate names it.
        out = out.replace(
            "zeste.workspace = true\n",
            "zeste = { workspace = true, features = [\"pages\"] }\naskama = \"0.16\"\n",
        );
    }
    for name in shared_dependencies(layer) {
        out.push_str(&format!("{name}.workspace = true\n"));
    }
    for (name, path) in deps {
        out.push_str(&format!("{name} = {{ path = \"{path}\" }}\n"));
    }
    out
}

/// A layer's first `lib.rs`: a models crate's `schema()` (empty) and
/// `migrations()`, an api crate's `api()`, the others a doc line.
pub fn layer_lib(domain: &str, layer: &str) -> String {
    match layer {
        "models" => format!(
            include_str!("../../templates/layer/models-lib.rs"),
            domain = domain
        ),
        "shared" => format!(
            include_str!("../../templates/layer/shared-lib.rs"),
            domain = domain
        ),
        "ops" => format!(
            include_str!("../../templates/layer/ops-lib.rs"),
            domain = domain
        ),
        "pages" => format!(
            include_str!("../../templates/layer/pages-lib.rs"),
            domain = domain
        ),
        _ => format!(
            include_str!("../../templates/layer/api-lib.rs"),
            domain = domain
        ),
    }
}

/// The line `app()` gets for a crate of a domain.
pub fn app_line(domain: &str, layer: &str) -> Option<String> {
    let crate_ident = ident(&krate(domain, layer));
    match layer {
        "models" => Some(format!(".models({crate_ident}::migrations())")),
        "api" => Some(format!(".api({crate_ident}::api())")),
        "pages" => Some(format!(".merge({crate_ident}::pages())")),
        _ => None,
    }
}

/// The comments that recall a model's syntax, in a model not `--bare`.
const MODEL_REMINDER: &str = include_str!("../../templates/model/reminder.rs");

/// A model's struct: its doc, the derive, its table, `id` and the fields
/// given (name, type).
pub fn model(name: &str, table: &str, fields: &[(String, String)], bare: bool) -> String {
    let mut out = format!(
        "/// {}.\n#[derive(Debug, Clone, Model)]\n#[model(table = \"{table}\")]\npub struct {name} {{\n    pub id: {name}Id,\n",
        described(name)
    );
    for (field, ty) in fields {
        out.push_str(&format!("    pub {field}: {ty},\n"));
    }
    if !bare {
        out.push_str(MODEL_REMINDER);
    }
    out.push_str("}\n");
    out
}
