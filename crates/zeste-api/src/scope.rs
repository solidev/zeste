//! [`Scope`]: what a credential limits its user to, beside the user's
//! rules: a personal API token made read-only or for some paths. [`AppState::enter`](crate::auth::AppState::enter)
//! refuses, with a 403, a request outside its identity's scope, before
//! anything else: resources, views, pages and plugin routes alike.
//!
//! A scope only narrows: what the user's rules refuse stays refused.

/// What a request asks for, as a scope reads it: its method and path.
#[derive(Debug, Clone, Copy, Default)]
pub struct Target<'a> {
    /// `GET`, `POST`…
    pub method: &'a str,
    /// `/api/devis/42`, without the query.
    pub path: &'a str,
}

impl<'a> Target<'a> {
    /// The target of `request`.
    pub fn of(request: &'a crate::Request) -> Target<'a> {
        Target {
            method: &request.method,
            path: &request.path,
        }
    }

    /// A method that reads only: `GET`, `HEAD`, `OPTIONS`.
    pub fn reads(&self) -> bool {
        ["GET", "HEAD", "OPTIONS"]
            .iter()
            .any(|m| self.method.eq_ignore_ascii_case(m))
    }
}

/// What a credential limits its user to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scope {
    /// Reads only (`GET`, `HEAD`, `OPTIONS`).
    pub read_only: bool,
    /// The paths it may call, by prefix (`/api/documents` lets in
    /// `/api/documents/12`, not `/api/documentsx`); every path when empty.
    pub paths: Vec<String>,
}

impl Scope {
    /// Does the scope let `target` in? A request whose target is not
    /// known (code that calls the pipeline itself) is refused: a limited
    /// credential is let in where it can be checked only.
    pub fn allows(&self, target: Option<&Target<'_>>) -> bool {
        let Some(target) = target else {
            return false;
        };
        if self.read_only && !target.reads() {
            return false;
        }
        self.paths.is_empty() || self.paths.iter().any(|p| under(target.path, p))
    }
}

/// A path without its trailing slash (`/a/` is `/a`, `/` stays).
fn trimmed(path: &str) -> &str {
    match path.len() > 1 {
        true => path.trim_end_matches('/'),
        false => path,
    }
}

/// Is `path` `prefix`, or below it?
fn under(path: &str, prefix: &str) -> bool {
    let (path, prefix) = (trimmed(path), trimmed(prefix));
    path == prefix || prefix == "/" || path.starts_with(&format!("{prefix}/"))
}

#[cfg(test)]
mod tests {
    use super::{Scope, Target};

    fn target<'a>(method: &'a str, path: &'a str) -> Target<'a> {
        Target { method, path }
    }

    #[test]
    fn a_scope_narrows_what_a_credential_reaches() {
        let read_only = Scope {
            read_only: true,
            ..Scope::default()
        };
        assert!(read_only.allows(Some(&target("GET", "/api/x"))));
        assert!(!read_only.allows(Some(&target("POST", "/api/x"))));
        let documents = Scope {
            paths: vec!["/api/documents".into()],
            ..Scope::default()
        };
        assert!(documents.allows(Some(&target("POST", "/api/documents/12"))));
        assert!(documents.allows(Some(&target("GET", "/api/documents/"))));
        assert!(!documents.allows(Some(&target("GET", "/api/documentsx"))));
        assert!(!documents.allows(Some(&target("GET", "/api/folders"))));
        // Where the target is not known, a limited credential is refused.
        assert!(!read_only.allows(None));
    }
}
