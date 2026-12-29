//! `routes`: the application's routes by domain, read from its OpenAPI
//! document, then the plugins' routes the document does not describe,
//! then what the plugins list (a site's pages).

use zeste_api::Application;
use zeste_api::serde_json::Value;

use super::{Cli, Options, Result};

impl Cli {
    /// `routes`: [`routes`] printed.
    pub(super) fn print_routes(&self, options: Options) -> Result {
        options.no_database()?;
        options.nothing_else()?;
        print!("{}", routes(&self.app));
        Ok(())
    }
}

/// The routes of the application, by domain, read from its OpenAPI
/// document: what `routes` prints.
pub fn routes(app: &Application) -> String {
    let mut out = String::new();
    for api in app.apis() {
        section(&mut out, api.name(), app.document_of(api).build(), app);
    }
    section(&mut out, "(the application)", beside_domains(app), app);
    // The plugins' routes the document does not describe: they serve the
    // application (its health, its metrics, its files, its docs), not its
    // API's clients.
    let unlisted = unlisted(app);
    if !unlisted.is_empty() {
        out.push_str("(the plugins', not in the OpenAPI document)\n");
        for line in unlisted {
            out.push_str(&line);
        }
    }
    // What the plugins serve through their fallback (a site's pages).
    for (title, routes) in app.listed_routes() {
        if routes.is_empty() {
            continue;
        }
        out.push_str(&format!("({title})\n"));
        for route in routes {
            let line = format!("  {:<40} {:<5} {}", route.path, route.method, route.by);
            out.push_str(line.trim_end());
            out.push('\n');
        }
    }
    out
}

/// The paths of `document` under `title`, each with its methods; nothing
/// for a document without paths.
fn section(out: &mut String, title: &str, document: Value, app: &Application) {
    let limits = app.body_limits();
    let Some(paths) = document["paths"].as_object() else {
        return;
    };
    if paths.is_empty() {
        return;
    }
    out.push_str(title);
    out.push('\n');
    for (path, operations) in paths {
        let methods: Vec<String> = operations
            .as_object()
            .map(|operations| {
                operations
                    .keys()
                    .map(|method| {
                        let method = method.to_ascii_uppercase();
                        match limits.iter().find(|(m, p, _)| *m == method && p == path) {
                            Some((_, _, bytes)) => {
                                format!("{method} (body up to {})", size(*bytes))
                            }
                            None => method,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push_str(&format!("  {path:<40} {}\n", methods.join(" ")));
    }
}

/// The application's document without its domains' paths: what it
/// describes beside them.
fn beside_domains(app: &Application) -> Value {
    let mut all = app.openapi();
    if let Some(paths) = all["paths"].as_object_mut() {
        for api in app.apis() {
            if let Some(own) = app.document_of(api).build()["paths"].as_object() {
                for path in own.keys() {
                    paths.remove(path);
                }
            }
        }
    }
    all
}

/// The lines of the plugins' routes the document does not describe.
fn unlisted(app: &Application) -> Vec<String> {
    let described = app.openapi();
    app.mounted_routes()
        .iter()
        .filter(|route| described["paths"].get(&route.path).is_none())
        .map(|route| {
            let path = match route.prefix() {
                // What is below it ends as the setting says, when the
                // route follows it (`/docs/…/`).
                Some(prefix) if route.follows_slash => app.slash().apply(&format!("{prefix}/…")),
                Some(prefix) => format!("{prefix}/…"),
                None => route.path.clone(),
            };
            let method = route.method.upper();
            match route.body_limit {
                Some(bytes) => format!("  {path:<40} {method} (body up to {})\n", size(bytes)),
                None => format!("  {path:<40} {method}\n"),
            }
        })
        .collect()
}

/// A size as `body_limit` says it: `2 GiB`, `64 MiB`, `512 KiB`, or bytes.
fn size(bytes: u64) -> String {
    for (unit, name) in [(1u64 << 30, "GiB"), (1 << 20, "MiB"), (1 << 10, "KiB")] {
        if bytes.is_multiple_of(unit) {
            return format!("{} {name}", bytes / unit);
        }
    }
    format!("{bytes} bytes")
}
