//! The words of the document made from the code's names and comments: a
//! doc comment's first sentence as an operation's summary
//! ([`summarized`]), a resource's title from its path ([`title_or`],
//! [`humane`]), one of its objects with its article ([`one_of`]).

/// A doc comment as a summary, its first sentence (of its first
/// paragraph, its lines joined), and the rest, the description.
pub(super) fn summarized(text: &str) -> (Option<String>, String) {
    let text = text.trim();
    let (first, others) = match text.split_once("\n\n") {
        Some((first, others)) => (first, others.trim()),
        None => (text, ""),
    };
    let first = first.split_whitespace().collect::<Vec<_>>().join(" ");
    if first.is_empty() {
        return (None, String::new());
    }
    // The first sentence: up to a period before a space, outside a code span.
    let mut code = false;
    let mut end = None;
    let chars: Vec<(usize, char)> = first.char_indices().collect();
    for (i, (at, c)) in chars.iter().enumerate() {
        match c {
            '`' => code = !code,
            '.' if !code && chars.get(i + 1).is_some_and(|(_, n)| *n == ' ') => {
                end = Some(*at);
                break;
            }
            _ => {}
        }
    }
    let (summary, tail) = match end {
        Some(at) => (&first[..at], first[at + 1..].trim()),
        None => (first.trim_end_matches('.'), ""),
    };
    let rest = match (tail.is_empty(), others.is_empty()) {
        (true, _) => others.to_owned(),
        (false, true) => tail.to_owned(),
        (false, false) => format!("{tail}\n\n{others}"),
    };
    (Some(summary.to_owned()), rest)
}

/// A title given, or one made from the path's last segment that is not a
/// `{segment}`: `network/stations` is `Stations`, `train_types` `Train types`.
pub fn title_or(given: &str, path: &str) -> String {
    if !given.is_empty() {
        return given.to_owned();
    }
    let last = path
        .rsplit('/')
        .find(|part| !part.is_empty() && !part.starts_with('{'))
        .unwrap_or(path);
    humane(last)
}

/// A name of code as words: `train_types` is `Train types`.
pub fn humane(name: &str) -> String {
    let words = name.replace(['_', '-'], " ");
    let mut chars = words.trim().chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A title inside a sentence: `Stations` is `stations`, an acronym
/// (`SIRET numbers`) is kept.
pub(super) fn lower_first(title: &str) -> String {
    let mut chars = title.chars();
    match (chars.next(), chars.next()) {
        (Some(first), Some(second)) if !second.is_uppercase() => {
            first.to_lowercase().chain(title.chars().skip(1)).collect()
        }
        _ => title.to_owned(),
    }
}

/// One of a model's objects, by its type's name: `TrainType` is
/// `a train type`, `Order` `an order`.
pub(super) fn one_of(model: &str) -> String {
    let mut words = String::new();
    for (i, c) in model.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            words.push(' ');
        }
        words.extend(c.to_lowercase());
    }
    let article = match words.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    };
    format!("{article} {words}")
}
