//! The text of the stream, as the protocol writes it: an event is its
//! lines (`event:`, `id:`, `data:`) and a blank line; `retry:` alone tells
//! the browser how long to wait before it connects again; a comment keeps
//! the connection open.

use std::time::Duration;

/// What a comment sends when no event came for a while.
pub(super) const KEEP_ALIVE: &[u8] = b": keep-alive\n\n";

/// One event: its name (the browser's `addEventListener(name, ..)`; none
/// is `message`), its id (what the browser sends back as `Last-Event-ID`
/// when it reconnects), its data (one line of JSON).
pub(super) fn event(name: Option<&str>, id: Option<&str>, data: &str) -> String {
    let mut frame = String::new();
    if let Some(name) = name {
        frame.push_str(&format!("event: {name}\n"));
    }
    if let Some(id) = id {
        frame.push_str(&format!("id: {id}\n"));
    }
    frame.push_str(&format!("data: {data}\n\n"));
    frame
}

/// The reconnection delay, in milliseconds: a block without data, which
/// the browser reads and dispatches no event for.
pub(super) fn retry(delay: Duration) -> String {
    format!("retry: {}\n\n", delay.as_millis())
}

/// An id the protocol can carry: `None`, with a log, for one with a line
/// break (it would end the line) or a NUL (the browser ignores it).
pub(super) fn checked_id(id: String) -> Option<String> {
    if id.contains(['\n', '\r', '\0']) {
        tracing::warn!(
            target: "zeste::sse",
            id = %id.escape_debug(),
            "an event's id holds a line break or a NUL: the event is sent without it"
        );
        return None;
    }
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_is_its_lines_and_a_blank_one() {
        assert_eq!(event(None, None, "1"), "data: 1\n\n");
        assert_eq!(
            event(Some("progress"), Some("3"), "{\"n\":3}"),
            "event: progress\nid: 3\ndata: {\"n\":3}\n\n"
        );
    }

    #[test]
    fn retry_is_in_milliseconds() {
        assert_eq!(retry(Duration::from_secs(3)), "retry: 3000\n\n");
    }

    #[test]
    fn an_id_with_a_line_break_is_left_out() {
        assert_eq!(checked_id("7".into()), Some("7".into()));
        assert_eq!(checked_id("7\n8".into()), None);
        assert_eq!(checked_id("7\r".into()), None);
    }
}
