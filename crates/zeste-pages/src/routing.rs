//! How a path finds its page: a path's parts, a pattern matched part by
//! part, the most specific pattern chosen, the canonical form of a path
//! (its trailing slash), two patterns that meet (a page hidden by an
//! API's route), and a segment's percent-encoding.

use zeste::api::TrailingSlash;

/// The parts of a path, empty ones dropped: `/pain//seigle/` is
/// `["pain", "seigle"]`.
pub(super) fn parts(path: &str) -> Vec<&str> {
    path.split('/').filter(|p| !p.is_empty()).collect()
}

/// The segments of `parts` along `pattern` (`/en/cosmetic-ingredient/{slug}`),
/// decoded; `None` when it does not match.
pub(super) fn matches(pattern: &str, parts: &[&str]) -> Option<Vec<(String, String)>> {
    let wanted = self::parts(pattern);
    if wanted.len() != parts.len() {
        return None;
    }
    let mut segments = Vec::new();
    for (want, part) in wanted.iter().zip(parts) {
        match segment_name(want) {
            Some(name) => segments.push((name.to_owned(), decode(part)?)),
            None if want == part => {}
            None => return None,
        }
    }
    Some(segments)
}

/// How specific a pattern is: for each part, whether it is fixed. Of two
/// patterns that match a path, the greater wins: the first part where
/// they differ is fixed in it (`pain/nouveau` before `pain/{slug}`),
/// whatever the order the pages were added in.
pub(super) fn specificity(pattern: &str) -> Vec<bool> {
    parts(pattern)
        .iter()
        .map(|part| segment_name(part).is_none())
        .collect()
}

/// The name of a segment part (`{slug}`: `slug`); `None` for a fixed one.
pub(super) fn segment_name(part: &str) -> Option<&str> {
    part.strip_prefix('{').and_then(|p| p.strip_suffix('}'))
}

/// The form of a path a site answers: its parts joined, with or without
/// a trailing slash as the site says (the root `/` as it is).
pub(super) fn canonical(parts: &[&str], slash: TrailingSlash) -> String {
    match parts.is_empty() {
        true => "/".to_owned(),
        false => slash.apply(&format!("/{}", parts.join("/"))),
    }
}

/// Whether a URL can match both patterns: a page's (`/a/{slug}`) and a
/// route's of the router (`/a/{id}`, `/docs/{*rest}`, which takes any
/// number of parts after it).
pub(super) fn overlap(page: &str, route: &str) -> bool {
    let (page, route) = (parts(page), parts(route));
    for (at, part) in route.iter().enumerate() {
        if part.starts_with("{*") {
            return page.len() >= at;
        }
        let Some(other) = page.get(at) else {
            return false;
        };
        let either = segment_name(part).is_some() || segment_name(other).is_some();
        if !either && part != other {
            return false;
        }
    }
    page.len() == route.len()
}

/// A segment as a URL writes it: what is not a letter, a digit or `-._~`
/// percent-encoded.
pub(super) fn encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// A segment as it was meant: its percent-encoding read; `None` for one
/// that is not UTF-8, or a `%` not followed by two hex digits.
pub(super) fn decode(part: &str) -> Option<String> {
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}
