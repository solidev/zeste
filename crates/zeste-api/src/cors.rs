//! CORS: what a browser is told about the origins that may call the API.
//!
//! A front end served from another origin (`admin.example` calling
//! `api.example`) is let through by the browser only when the API says so:
//! first a preflight (`OPTIONS`, with `Origin` and
//! `Access-Control-Request-*`), then on each answer
//! `Access-Control-Allow-Origin`. Off unless origins are given: an API and
//! its client on one origin need nothing.
//!
//! ```
//! # use zeste_api::{Application, cors::Cors};
//! # fn app(app: Application) -> Result<Application, String> {
//! // ZESTE_CORS_ORIGINS and the variables beside it:
//! let cors = Cors::from_env()?;
//! // or in code:
//! let cors = Cors::origins(["https://admin.example"]).allow_headers(["x-route-url"]);
//! # let app =
//! app.with(cors)
//! # ; Ok(app)
//! # }
//! ```
//!
//! Both adapters apply it around the whole application, before routing,
//! as Django's `django-cors-headers` does: a preflight is answered on any
//! path, and every answer carries the headers, an adapter's own `404` and
//! `405` included. axum: [`Application::router`](crate::Application::router)
//! (tower-http's `CorsLayer`); actix-web: `App::wrap(app.actix_cors())`
//! (actix-cors), which zeste's `serve` does.

#[cfg(test)]
mod tests;

use crate::plugin::{Plugin, Setup};

/// The request headers a browser may send by default: what a client of a
/// JSON API with a token sends.
pub const ALLOW_HEADERS: &[&str] = &[
    "accept",
    "authorization",
    "content-type",
    "user-agent",
    "x-requested-with",
];

/// The answer headers a browser lets the client read by default: those
/// zeste sets for it (a download's name, the cache's validators and state,
/// the database position a client sends back).
pub const EXPOSE_HEADERS: &[&str] = &[
    "content-disposition",
    "etag",
    "last-modified",
    "x-zeste-cache",
    crate::auth::POSITION_HEADER,
];

/// The methods zeste serves.
pub const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

/// Which origins may call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origins {
    /// None: CORS off.
    None,
    /// Every one (`*`).
    Any,
    /// These, exactly (`https://admin.example`).
    List(Vec<String>),
}

/// The CORS settings of an application (a [`Plugin`]).
#[derive(Debug, Clone)]
pub struct Cors {
    /// The origins allowed.
    pub origins: Origins,
    /// The request headers allowed: [`ALLOW_HEADERS`] and those added.
    pub allow_headers: Vec<String>,
    /// The answer headers exposed: [`EXPOSE_HEADERS`] and those added.
    pub expose_headers: Vec<String>,
    /// Cookies and HTTP authentication sent along (`credentials:
    /// "include"`). Off: zeste's tokens are a header.
    pub credentials: bool,
    /// How long a browser keeps a preflight's answer, in seconds.
    pub max_age: u64,
}

impl Default for Cors {
    /// Off.
    fn default() -> Cors {
        Cors {
            origins: Origins::None,
            allow_headers: ALLOW_HEADERS.iter().map(|h| (*h).to_owned()).collect(),
            expose_headers: EXPOSE_HEADERS.iter().map(|h| (*h).to_owned()).collect(),
            credentials: false,
            max_age: 86_400,
        }
    }
}

fn listed(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .collect()
}

fn add(to: &mut Vec<String>, names: impl IntoIterator<Item = impl Into<String>>) {
    for name in names {
        let name: String = name.into().to_ascii_lowercase();
        if !to.contains(&name) {
            to.push(name);
        }
    }
}

impl Cors {
    /// These origins.
    pub fn origins(origins: impl IntoIterator<Item = impl Into<String>>) -> Cors {
        Cors {
            origins: Origins::List(origins.into_iter().map(Into::into).collect()),
            ..Cors::default()
        }
    }

    /// Every origin (`*`).
    pub fn any() -> Cors {
        Cors {
            origins: Origins::Any,
            ..Cors::default()
        }
    }

    /// Request headers allowed besides [`ALLOW_HEADERS`].
    pub fn allow_headers(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Cors {
        add(&mut self.allow_headers, names);
        self
    }

    /// Answer headers exposed besides [`EXPOSE_HEADERS`].
    pub fn expose_headers(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Cors {
        add(&mut self.expose_headers, names);
        self
    }

    /// Credentials sent along: only with origins listed.
    pub fn credentials(mut self, on: bool) -> Cors {
        self.credentials = on;
        self
    }

    /// How long a preflight is kept, in seconds.
    pub fn max_age(mut self, seconds: u64) -> Cors {
        self.max_age = seconds;
        self
    }

    /// From the environment:
    ///
    /// | | |
    /// | --- | --- |
    /// | `ZESTE_CORS_ORIGINS` | comma-separated, or `*`; none: off |
    /// | `ZESTE_CORS_ALLOW_HEADERS` | request headers besides [`ALLOW_HEADERS`] |
    /// | `ZESTE_CORS_EXPOSE_HEADERS` | answer headers besides [`EXPOSE_HEADERS`] |
    /// | `ZESTE_CORS_CREDENTIALS` | `true` to send credentials |
    /// | `ZESTE_CORS_MAX_AGE` | seconds a preflight is kept (86400) |
    ///
    /// Credentials with `*`, a list without a valid origin, a number that
    /// is not one, or credentials that are neither `true` nor `false`: an
    /// error.
    pub fn from_env() -> Result<Cors, String> {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        let mut cors = match var("ZESTE_CORS_ORIGINS") {
            None => Cors::default(),
            Some(v) if v.trim() == "*" => Cors::any(),
            Some(v) => Cors::origins(listed(&v)),
        };
        if let Some(v) = var("ZESTE_CORS_ALLOW_HEADERS") {
            cors = cors.allow_headers(listed(&v));
        }
        if let Some(v) = var("ZESTE_CORS_EXPOSE_HEADERS") {
            cors = cors.expose_headers(listed(&v));
        }
        if let Some(v) = var("ZESTE_CORS_CREDENTIALS") {
            let credentials =
                zeste_db::settings::parse_flag("ZESTE_CORS_CREDENTIALS", Some(v.trim()))?;
            cors.credentials = credentials.unwrap_or(false);
        }
        if let Some(v) = var("ZESTE_CORS_MAX_AGE") {
            cors.max_age = v
                .trim()
                .parse()
                .map_err(|_| format!("ZESTE_CORS_MAX_AGE: not a number of seconds: {v}"))?;
        }
        cors.check()?;
        Ok(cors)
    }

    /// What browsers refuse, refused here first.
    pub fn check(&self) -> Result<(), String> {
        match &self.origins {
            Origins::Any if self.credentials => Err(
                "CORS: credentials cannot go with every origin (`*`): browsers refuse it; list the origins"
                    .to_owned(),
            ),
            Origins::List(list) => {
                for origin in list {
                    let ok = (origin.starts_with("http://") || origin.starts_with("https://"))
                        && !origin.ends_with('/')
                        && origin.chars().all(|c| c.is_ascii_graphic());
                    if !ok {
                        return Err(format!(
                            "CORS: not an origin (scheme://host[:port], no path): {origin}"
                        ));
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Whether it does anything.
    pub fn is_on(&self) -> bool {
        self.origins != Origins::None
    }
}

/// The variables [`Cors::from_env`] reads.
pub const VARIABLES: &[&str] = &[
    "ZESTE_CORS_ORIGINS",
    "ZESTE_CORS_ALLOW_HEADERS",
    "ZESTE_CORS_EXPOSE_HEADERS",
    "ZESTE_CORS_CREDENTIALS",
    "ZESTE_CORS_MAX_AGE",
];

impl Plugin for Cors {
    /// Kept for the adapters. A setting browsers refuse is a mistake in
    /// the application's code: it stops the build.
    #[allow(
        clippy::panic,
        reason = "a setting browsers refuse, said when the application starts"
    )]
    fn install(self, setup: &mut Setup<'_>) {
        if let Err(e) = self.check() {
            panic!("{e}");
        }
        setup.variables(VARIABLES);
        setup.service(self);
    }
}

/// The application's CORS, if on.
#[cfg(any(feature = "axum", feature = "actix"))]
pub(crate) fn of(services: &crate::plugin::Services) -> Option<Cors> {
    services.get::<Cors>().filter(|c| c.is_on()).cloned()
}

#[cfg(feature = "axum")]
impl Cors {
    /// tower-http's layer for these settings.
    pub fn layer(&self) -> tower_http::cors::CorsLayer {
        use tower_http::cors::{AllowOrigin, CorsLayer};
        let values = |names: &[String]| -> Vec<axum::http::HeaderValue> {
            names.iter().filter_map(|n| n.parse().ok()).collect()
        };
        let names = |names: &[String]| -> Vec<axum::http::HeaderName> {
            names.iter().filter_map(|n| n.parse().ok()).collect()
        };
        let origin = match &self.origins {
            Origins::Any => AllowOrigin::any(),
            Origins::List(list) => AllowOrigin::list(values(list)),
            Origins::None => AllowOrigin::list(Vec::<axum::http::HeaderValue>::new()),
        };
        let methods: Vec<axum::http::Method> =
            METHODS.iter().filter_map(|m| m.parse().ok()).collect();
        CorsLayer::new()
            .allow_origin(origin)
            .allow_methods(methods)
            .allow_headers(names(&self.allow_headers))
            .expose_headers(names(&self.expose_headers))
            .allow_credentials(self.credentials)
            .max_age(std::time::Duration::from_secs(self.max_age))
    }
}

#[cfg(feature = "actix")]
impl Cors {
    /// actix-cors' middleware for these settings.
    pub fn actix(&self) -> actix_cors::Cors {
        let mut cors = actix_cors::Cors::default()
            .allowed_methods(METHODS.iter().copied())
            .allowed_headers(self.allow_headers.iter().map(String::as_str))
            .expose_headers(self.expose_headers.iter().map(String::as_str))
            .max_age(usize::try_from(self.max_age).unwrap_or(usize::MAX));
        cors = match &self.origins {
            Origins::Any => cors.allow_any_origin().send_wildcard(),
            Origins::List(list) => list.iter().fold(cors, |c, o| c.allowed_origin(o)),
            Origins::None => cors,
        };
        if self.credentials {
            cors = cors.supports_credentials();
        }
        cors
    }
}
