//! What a request asks of a file it may already have: a range of it
//! (`Range`, `If-Range`), or nothing when its copy is current
//! (`If-None-Match`, `If-Modified-Since`). HTTP's rules (RFC 9110), with no
//! storage: the tests below are all of it.

use jiff::Timestamp;
use jiff::fmt::rfc2822::DateTimeParser;

/// The part of a file to send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked {
    /// The whole file: no range, several ranges, a range that is not one,
    /// or an `If-Range` the file no longer matches.
    Whole,
    /// From the first byte to the last, both included.
    Part(u64, u64),
    /// A range outside the file: a 416.
    Outside,
}

/// The part of a file of `size` bytes that `range` asks for.
pub(super) fn asked(
    range: Option<&str>,
    if_range: Option<&str>,
    etag: Option<&str>,
    modified: &str,
    size: u64,
) -> Asked {
    let Some(range) = range else {
        return Asked::Whole;
    };
    // A range of the copy the client has: the whole file when it changed.
    if let Some(validator) = if_range.map(str::trim)
        && Some(validator) != etag
        && validator != modified
    {
        return Asked::Whole;
    }
    let Some(spec) = range.trim().strip_prefix("bytes=") else {
        return Asked::Whole;
    };
    // Several ranges: the whole file, as many servers answer them.
    if spec.contains(',') {
        return Asked::Whole;
    }
    let Some((first, last)) = spec.trim().split_once('-') else {
        return Asked::Whole;
    };
    match (first.trim(), last.trim()) {
        // The last `n` bytes.
        ("", n) => match n.parse::<u64>() {
            Ok(0) => Asked::Outside,
            Ok(_) if size == 0 => Asked::Outside,
            Ok(n) => Asked::Part(size.saturating_sub(n), size - 1),
            Err(_) => Asked::Whole,
        },
        (first, last) => {
            let Ok(first) = first.parse::<u64>() else {
                return Asked::Whole;
            };
            let last = match last {
                "" => u64::MAX,
                last => match last.parse::<u64>() {
                    Ok(last) if last >= first => last,
                    _ => return Asked::Whole,
                },
            };
            match first >= size {
                true => Asked::Outside,
                false => Asked::Part(first, last.min(size - 1)),
            }
        }
    }
}

/// Is the client's copy current? By its `If-None-Match` when it sends one
/// (`*`, or a tag of the list, weak or not), else by its
/// `If-Modified-Since` (to the second).
pub(super) fn not_modified(
    if_none_match: Option<&str>,
    if_modified_since: Option<&str>,
    etag: Option<&str>,
    modified: Timestamp,
) -> bool {
    if let Some(tags) = if_none_match {
        return tags
            .split(',')
            .map(str::trim)
            .any(|tag| tag == "*" || Some(tag.strip_prefix("W/").unwrap_or(tag)) == etag);
    }
    let Some(since) = if_modified_since.and_then(rfc2822) else {
        return false;
    };
    modified.as_second() <= since.as_second()
}

/// A date as a client sends it back, in a header.
fn rfc2822(text: &str) -> Option<Timestamp> {
    DateTimeParser::new().parse_timestamp(text).ok()
}

/// A date as HTTP writes it: `Tue, 08 Dec 2026 21:10:00 GMT`.
pub(super) fn http_date(date: Timestamp) -> String {
    date.strftime("%a, %d %b %Y %H:%M:%S GMT").to_string()
}

/// The `ETag` of a stored key: its content's SHA-1, which its folders
/// hold (`plans/9f/3c…/plan.pdf`, as an upload is stored), strong (a key's
/// content never changes); else the store's own tag (a key named
/// otherwise: a resized copy, a file put there by another application).
pub(super) fn etag_of(key: &str, stored: Option<&str>) -> Option<String> {
    let mut parts = key.rsplit('/').skip(1);
    let (rest, start) = (parts.next(), parts.next());
    let hex =
        |part: &str, len: usize| part.len() == len && part.bytes().all(|b| b.is_ascii_hexdigit());
    match (start, rest) {
        (Some(start), Some(rest)) if hex(start, 2) && hex(rest, 38) => {
            Some(format!("\"{start}{rest}\""))
        }
        _ => stored.map(|tag| match tag.starts_with('"') || tag.starts_with("W/") {
            true => tag.to_owned(),
            false => format!("\"{tag}\""),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATE: &str = "Tue, 08 Dec 2026 21:10:00 GMT";

    fn part(range: &str, size: u64) -> Asked {
        asked(Some(range), None, Some("\"a\""), DATE, size)
    }

    #[test]
    fn a_range_of_a_file() {
        assert_eq!(part("bytes=0-9", 100), Asked::Part(0, 9));
        assert_eq!(part("bytes=90-", 100), Asked::Part(90, 99));
        assert_eq!(part("bytes=90-500", 100), Asked::Part(90, 99));
        assert_eq!(part("bytes=-10", 100), Asked::Part(90, 99));
        assert_eq!(part("bytes=-500", 100), Asked::Part(0, 99));
        assert_eq!(part("bytes=100-", 100), Asked::Outside);
        assert_eq!(part("bytes=-0", 100), Asked::Outside);
        assert_eq!(part("bytes=0-", 0), Asked::Outside);
        // What is not one range: the whole file.
        assert_eq!(part("bytes=0-1,5-6", 100), Asked::Whole);
        assert_eq!(part("bytes=9-0", 100), Asked::Whole);
        assert_eq!(part("items=0-9", 100), Asked::Whole);
        assert_eq!(part("bytes=a-b", 100), Asked::Whole);
        assert_eq!(asked(None, None, None, DATE, 100), Asked::Whole);
    }

    #[test]
    fn if_range_keeps_a_range_of_the_same_copy() {
        let etag = Some("\"a\"");
        let same = asked(Some("bytes=0-9"), Some("\"a\""), etag, DATE, 100);
        assert_eq!(same, Asked::Part(0, 9));
        let dated = asked(Some("bytes=0-9"), Some(DATE), etag, DATE, 100);
        assert_eq!(dated, Asked::Part(0, 9));
        let changed = asked(Some("bytes=0-9"), Some("\"b\""), etag, DATE, 100);
        assert_eq!(changed, Asked::Whole);
    }

    #[test]
    fn a_copy_that_is_current() {
        let modified = rfc2822(DATE).unwrap();
        let etag = Some("\"a\"");
        assert!(not_modified(Some("\"a\""), None, etag, modified));
        assert!(not_modified(Some("\"x\", W/\"a\""), None, etag, modified));
        assert!(not_modified(Some("*"), None, etag, modified));
        assert!(!not_modified(Some("\"b\""), Some(DATE), etag, modified));
        assert!(not_modified(None, Some(DATE), etag, modified));
        let before = "Tue, 08 Dec 2026 21:09:59 GMT";
        assert!(!not_modified(None, Some(before), etag, modified));
        assert!(!not_modified(None, Some("yesterday"), etag, modified));
        assert_eq!(http_date(modified), DATE);
    }

    #[test]
    fn the_etag_of_a_key() {
        let hash = "9f3c2e1d0a9f3c2e1d0a9f3c2e1d0a9f3c2e1d0a";
        let key = format!("plans/{}/{}/plan.pdf", &hash[..2], &hash[2..]);
        assert_eq!(etag_of(&key, Some("x")), Some(format!("\"{hash}\"")));
        let bare = format!("{}/{}/plan.pdf", &hash[..2], &hash[2..]);
        assert_eq!(etag_of(&bare, None), Some(format!("\"{hash}\"")));
        // Named otherwise: the store's tag, quoted.
        assert_eq!(
            etag_of("plans/plan.pdf", Some("12-34")),
            Some("\"12-34\"".to_owned())
        );
        assert_eq!(
            etag_of("plans/plan.pdf", Some("\"s3\"")),
            Some("\"s3\"".to_owned())
        );
        assert_eq!(etag_of("plan.pdf", None), None);
    }
}
