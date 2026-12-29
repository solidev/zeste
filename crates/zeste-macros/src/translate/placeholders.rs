//! The values a text names: `{name}`, as Rust's `format!` reads it
//! (`{name:>5}` with a format, `{{` and `}}` for braces).

/// The names of a text's values, each once, in order; or what is wrong
/// with its braces.
pub fn names(text: &str) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
            }
            '{' => {
                let mut inside = String::new();
                let closed = chars.by_ref().any(|c| {
                    c == '}' || {
                        inside.push(c);
                        false
                    }
                });
                if !closed {
                    return Err(format!(
                        "a `{{` without its `}}` in `{text}`: write `{{{{` for a brace"
                    ));
                }
                let name = value_name(text, &inside)?;
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            '}' => {
                return Err(format!(
                    "a `}}` without its `{{` in `{text}`: write `}}}}` for a brace"
                ));
            }
            _ => {}
        }
    }
    Ok(names)
}

/// The name of `{inside}`, before its format.
fn value_name(text: &str, inside: &str) -> Result<String, String> {
    let name = inside.split(':').next().unwrap_or("").trim();
    let shaped = name
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    match shaped {
        true => Ok(name.to_owned()),
        false => Err(format!(
            "`{{{inside}}}` is not a value's name, in `{text}`: a text names its values (`{{name}}`)"
        )),
    }
}

/// A text without values, its braces read: `{{` is `{`.
pub fn plain(text: &str) -> String {
    text.replace("{{", "\u{0}")
        .replace("}}", "}")
        .replace('\u{0}', "{")
}

/// Each value a text names and its format (`>3` of `{n:>3}`, empty
/// without one), in order, each once (its first format).
pub fn formats(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for piece in pieces_with_formats(text) {
        if let (Some(name), format) = piece
            && !out.iter().any(|(n, _)| *n == name)
        {
            out.push((name, format));
        }
    }
    out
}

/// The values of a text with their formats (`None` for its text's
/// pieces).
fn pieces_with_formats(text: &str) -> Vec<(Option<String>, String)> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
            }
            '{' => {
                let inside: String = chars.by_ref().take_while(|c| *c != '}').collect();
                let (name, format) = inside.split_once(':').unwrap_or((&inside, ""));
                out.push((Some(name.trim().to_owned()), format.to_owned()));
            }
            _ => {}
        }
    }
    out
}

/// A piece of a text: as it is, or a value by its name.
pub enum Piece {
    Text(String),
    Value(String),
}

/// A text cut at its values (`{{` read as `{`, a value's format left out):
/// what a library's call writes with its values when the application
/// gives the translation.
pub fn pieces(text: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut literal = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                literal.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                literal.push('}');
            }
            '{' => {
                let inside: String = chars.by_ref().take_while(|c| *c != '}').collect();
                if !literal.is_empty() {
                    out.push(Piece::Text(std::mem::take(&mut literal)));
                }
                let name = inside.split(':').next().unwrap_or("").trim().to_owned();
                out.push(Piece::Value(name));
            }
            other => literal.push(other),
        }
    }
    if !literal.is_empty() {
        out.push(Piece::Text(literal));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_a_text() {
        assert_eq!(names("{n} {name:>5} {n} {{x}}").unwrap(), ["n", "name"]);
        assert!(
            names("{}")
                .unwrap_err()
                .contains("`{}` is not a value's name")
        );
        assert!(
            names("{0}")
                .unwrap_err()
                .contains("`{0}` is not a value's name")
        );
        assert!(
            names("a { b")
                .unwrap_err()
                .contains("a `{` without its `}`")
        );
        assert!(
            names("a } b")
                .unwrap_err()
                .contains("a `}` without its `{`")
        );
        assert_eq!(plain("{{a}} b}}"), "{a} b}");
    }
}
