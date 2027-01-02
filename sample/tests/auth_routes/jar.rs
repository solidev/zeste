//! A browser's cookie jar, small: it keeps what `Set-Cookie` headers set
//! and sends a cookie only to the paths its `Path` attribute matches
//! (RFC 6265, 5.1.4), the longest path first. A test that writes the
//! `Cookie` header by hand sends what a browser would not; this one sends
//! what it would.

use std::sync::Mutex;

/// One cookie: its name, value and path.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub name: String,
    pub value: String,
    pub path: String,
}

/// The cookies a browser holds.
#[derive(Debug, Default)]
pub struct Jar(Mutex<Vec<Kept>>);

impl Jar {
    /// Every `Set-Cookie` of `answer` kept, or removed when `Max-Age=0`.
    pub fn store(&self, answer: &zeste::testing::Response) {
        let mut kept = self.0.lock().unwrap();
        for (_, line) in answer.headers().iter().filter(|(n, _)| n == "set-cookie") {
            let (cookie, gone) = parse(line);
            kept.retain(|k| !(k.name == cookie.name && k.path == cookie.path));
            if !gone {
                kept.push(cookie);
            }
        }
    }

    /// The `Cookie` header a browser sends to `path` (empty: none).
    pub fn header(&self, path: &str) -> String {
        let mut sent: Vec<Kept> = self
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|k| matches(&k.path, path))
            .cloned()
            .collect();
        sent.sort_by_key(|k| std::cmp::Reverse(k.path.len()));
        let pairs: Vec<String> = sent
            .iter()
            .map(|k| format!("{}={}", k.name, k.value))
            .collect();
        pairs.join("; ")
    }

    /// The cookies kept named `name`.
    pub fn named(&self, name: &str) -> Vec<Kept> {
        let kept = self.0.lock().unwrap();
        kept.iter().filter(|k| k.name == name).cloned().collect()
    }

    /// The cookie `name` dropped: its `Max-Age` has passed.
    pub fn expire(&self, name: &str) {
        self.0.lock().unwrap().retain(|k| k.name != name);
    }

    /// A cookie put in the jar as an older zeste would have set it.
    pub fn put(&self, name: &str, value: &str, path: &str) {
        self.0.lock().unwrap().push(Kept {
            name: name.to_owned(),
            value: value.to_owned(),
            path: path.to_owned(),
        });
    }
}

/// A `Set-Cookie` line: the cookie, and whether it is cleared.
fn parse(line: &str) -> (Kept, bool) {
    let mut parts = line.split(';').map(str::trim);
    let (name, value) = parts.next().unwrap().split_once('=').unwrap();
    let mut path = "/".to_owned();
    let mut gone = false;
    for part in parts {
        if let Some(p) = part.strip_prefix("Path=") {
            path = p.to_owned();
        }
        if part == "Max-Age=0" {
            gone = true;
        }
    }
    let cookie = Kept {
        name: name.to_owned(),
        value: value.to_owned(),
        path,
    };
    (cookie, gone)
}

/// RFC 6265's path match: the same path, or a prefix ending at a `/`.
fn matches(cookie: &str, request: &str) -> bool {
    let request = request.split('?').next().unwrap_or("/");
    request == cookie
        || (request.starts_with(cookie)
            && (cookie.ends_with('/') || request[cookie.len()..].starts_with('/')))
}
