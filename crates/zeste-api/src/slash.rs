//! Whether the paths end with a `/`: `/stations` or `/stations/`.
//!
//! One setting for the application ([`Application::trailing_slash`]),
//! which a domain may override ([`Api::trailing_slash`]): every path zeste
//! writes or reads follows it (the routes on both frameworks and in zeste's
//! own dispatcher, the OpenAPI document, `zeste routes`, the test client's
//! typed calls). The other form of a path is a `404`: zeste does not
//! redirect (Django's `APPEND_SLASH` does, DRF's routers do not).
//!
//! [`Application::trailing_slash`]: crate::Application::trailing_slash
//! [`Api::trailing_slash`]: crate::Api::trailing_slash

#[cfg(test)]
mod tests;

/// Whether the paths end with a `/`: see the [module](self).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum TrailingSlash {
    /// `/stations`, `/stations/3`, `/stations/3/delay`: zeste's default
    /// (DRF's `trailing_slash=False`). `/stations/` is a 404.
    #[default]
    Never,
    /// `/stations/`, `/stations/3/`, `/stations/3/delay/`: DRF's routers'
    /// default (`trailing_slash=True`). `/stations` is a 404.
    Always,
}

impl TrailingSlash {
    /// `path` (written without its trailing `/`, `/stations/{id}`) in this
    /// form: `/stations/{id}/` under [`Always`](TrailingSlash::Always),
    /// as it is under [`Never`](TrailingSlash::Never). The root `/` is
    /// left as it is.
    pub fn apply(self, path: &str) -> String {
        match self {
            TrailingSlash::Always if !path.ends_with('/') => format!("{path}/"),
            _ => path.to_owned(),
        }
    }

    /// `path` without its trailing `/` (the root `/` kept): the form two
    /// paths are compared in.
    pub fn canonical(path: &str) -> &str {
        match path.len() > 1 {
            true => path.strip_suffix('/').unwrap_or(path),
            false => path,
        }
    }

    /// Whether `path` ends with the `/` this form asks for: what a route
    /// whose path has a tail (`/docs/*`) checks of the request's.
    pub fn fits(self, path: &str) -> bool {
        let slashed = path.len() > 1 && path.ends_with('/');
        slashed == (self == TrailingSlash::Always)
    }

    /// `never` or `always`, as `zeste routes` says it.
    pub fn name(self) -> &'static str {
        match self {
            TrailingSlash::Never => "never",
            TrailingSlash::Always => "always",
        }
    }
}
