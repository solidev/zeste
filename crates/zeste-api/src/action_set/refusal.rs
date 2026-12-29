//! The checks across a host's action sets, as `const fn`s the derives
//! call in a `const` item: the first clash found, then its sentence,
//! written into a buffer at compile time so that the compile error names
//! the two actions and their sets.

use super::Declared;

/// The longest sentence; a longer one is cut.
const LENGTH: usize = 1024;

/// The sentence of a clash across sets: what the `const` item panics
/// with, a compile error.
pub struct Refusal {
    bytes: [u8; LENGTH],
    len: usize,
}

impl Refusal {
    /// The sentence.
    pub const fn as_str(&self) -> &str {
        match core::str::from_utf8(self.bytes.split_at(self.len).0) {
            Ok(text) => text,
            Err(_) => "two action sets share an action's name or route",
        }
    }

    /// `parts`, one after the other.
    const fn of(parts: &[&str]) -> Refusal {
        let mut refusal = Refusal {
            bytes: [0; LENGTH],
            len: 0,
        };
        let mut p = 0;
        while p < parts.len() {
            let bytes = parts[p].as_bytes();
            let mut i = 0;
            while i < bytes.len() && refusal.len < LENGTH {
                refusal.bytes[refusal.len] = bytes[i];
                refusal.len += 1;
                i += 1;
            }
            p += 1;
        }
        refusal
    }
}

/// The sets of `host` (each its name and its actions): the first two
/// actions of two sets that share a name (of one kind) or a route, told;
/// `None` when there are none.
pub const fn refusal(host: &str, sets: &[(&str, &[Declared])]) -> Option<Refusal> {
    let mut a = 0;
    while a < sets.len() {
        let mut b = a + 1;
        while b < sets.len() {
            if let Some(refusal) = between(host, sets[a], sets[b]) {
                return Some(refusal);
            }
            b += 1;
        }
        a += 1;
    }
    None
}

/// The first clash between two sets.
const fn between(
    host: &str,
    (first, firsts): (&str, &[Declared]),
    (second, seconds): (&str, &[Declared]),
) -> Option<Refusal> {
    let mut i = 0;
    while i < firsts.len() {
        let mut j = 0;
        while j < seconds.len() {
            let (one, other) = (&firsts[i], &seconds[j]);
            if one.detail == other.detail && same(one.name, other.name) {
                return Some(Refusal::of(&[
                    "the action sets `",
                    first,
                    "` and `",
                    second,
                    "` of `",
                    host,
                    "` both have an action named `",
                    one.name,
                    "` (",
                    kind(one.detail),
                    "): a request finds its action by name, and the name is its rules' and \
                     its operationId's. Rename one (`#[action(.., name = \"…\")]`)",
                ]));
            }
            if one.detail == other.detail
                && same(one.method, other.method)
                && same(one.shape, other.shape)
            {
                return Some(Refusal::of(&[
                    "the actions `",
                    one.name,
                    "` (set `",
                    first,
                    "`) and `",
                    other.name,
                    "` (set `",
                    second,
                    "`) of `",
                    host,
                    "` both answer ",
                    one.method,
                    " at ",
                    place(other.path),
                    other.path,
                    place_end(other.path),
                    " (",
                    kind(one.detail),
                    "): give one another `path` or another method",
                ]));
            }
            j += 1;
        }
        i += 1;
    }
    None
}

/// On the list, or on an object.
const fn kind(detail: bool) -> &'static str {
    match detail {
        true => "on an object",
        false => "on the list",
    }
}

/// A path quoted, or the host's own.
const fn place(path: &str) -> &'static str {
    match path.is_empty() {
        true => "its own path",
        false => "`",
    }
}

const fn place_end(path: &str) -> &'static str {
    match path.is_empty() {
        true => "",
        false => "`",
    }
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn action(name: &'static str, method: &'static str, path: &'static str) -> Declared {
        Declared {
            name,
            detail: true,
            method,
            path,
            shape: path,
        }
    }

    #[test]
    fn two_sets_of_one_name_are_told() {
        let scans: &[Declared] = &[action("upload", "POST", "scans")];
        let print: &[Declared] = &[action("upload", "POST", "print")];
        let told = refusal("ProjectResource", &[("Scans", scans), ("Print", print)]);
        let text = told.expect("a clash");
        assert!(text.as_str().starts_with(
            "the action sets `Scans` and `Print` of `ProjectResource` both have an action \
             named `upload` (on an object)"
        ));
    }

    #[test]
    fn two_sets_of_one_route_are_told() {
        let scans: &[Declared] = &[action("upload", "POST", "scans")];
        let print: &[Declared] = &[action("send", "POST", "scans")];
        let told = refusal("P", &[("Scans", scans), ("Print", print)]).expect("a clash");
        assert_eq!(
            told.as_str(),
            "the actions `upload` (set `Scans`) and `send` (set `Print`) of `P` both answer \
             POST at `scans` (on an object): give one another `path` or another method"
        );
    }

    #[test]
    fn a_name_is_one_whatever_its_method_and_distinct_sets_pass() {
        let scans: &[Declared] = &[action("upload", "POST", "scans")];
        let print: &[Declared] = &[action("upload", "GET", "scans")];
        assert!(refusal("P", &[("Scans", scans), ("Print", print)]).is_some());
        let print: &[Declared] = &[action("print", "GET", "scans")];
        assert!(refusal("P", &[("Scans", scans), ("Print", print)]).is_none());
    }
}
