//! The names a domain, a model and a resource take.

/// The layers of a domain, from the bottom: each may depend on those
/// before it, never on those after.
pub const LAYERS: [&str; 5] = ["models", "shared", "ops", "api", "pages"];

/// A layer's place among [`LAYERS`], from the bottom; `None` for what is
/// not a layer.
pub fn layer_rank(layer: &str) -> Option<usize> {
    LAYERS.iter().position(|l| *l == layer)
}

/// A domain's name: lowercase letters, digits and `-`, starting with a
/// letter.
pub fn check_domain(name: &str) -> crate::Result {
    let ok = name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.ends_with('-');
    if ok && name == "zeste" {
        // Its crates would be named as the framework's (`zeste-api`).
        return Err(
            "`zeste` is not a domain name: its crates would be zeste's own; rename it".into(),
        );
    }
    match ok {
        true => Ok(()),
        false => Err(format!(
            "`{name}` is not a domain name: lowercase letters, digits and `-`, starting with a letter"
        )
        .into()),
    }
}

/// A model's name: `Train`, `RailCar`.
pub fn check_model(name: &str) -> crate::Result {
    let ok = name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        && name.chars().all(|c| c.is_ascii_alphanumeric());
    match ok {
        true => Ok(()),
        false => Err(format!("`{name}` is not a model name: CamelCase, as a Rust type").into()),
    }
}

/// The crate of a layer: `fleet-models`.
pub fn krate(domain: &str, layer: &str) -> String {
    format!("{domain}-{layer}")
}

/// The same, as Rust names it: `fleet_models`.
pub fn ident(krate: &str) -> String {
    krate.replace('-', "_")
}

/// `RailCar` → `rail_car`.
pub fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// `rail_car` → `rail_cars`, `bus` → `buses`, `category` → `categories`.
pub fn plural(word: &str) -> String {
    if let Some(stem) = word.strip_suffix('y')
        && !stem.ends_with(['a', 'e', 'i', 'o', 'u'])
    {
        return format!("{stem}ies");
    }
    if word.ends_with('s') || word.ends_with('x') || word.ends_with("ch") || word.ends_with("sh") {
        return format!("{word}es");
    }
    format!("{word}s")
}

/// `railway-app` → `Railway app`.
pub fn title(name: &str) -> String {
    let words = name.replace(['-', '_'], " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests;
