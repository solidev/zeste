//! The messages of a crate's code: each `tr!(..)` and `#[msg(..)]` of its
//! Rust files, read as tokens (so that a call inside another macro is
//! found), and each `tr!(..)` of its templates.

use std::str::FromStr;

use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// A message the code uses.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// `ctx = ".."`.
    pub context: Option<String>,
    /// The master's text, or the id.
    pub id: String,
    /// The master's plural.
    pub plural: Option<String>,
    /// Whether `id` is an id (`id = ".."`).
    pub is_id: bool,
    /// Where: `src/lib.rs:12`.
    pub place: String,
    /// What the code says to the translator: a `// Translators:` comment
    /// above a call, a message's doc comment.
    pub comments: Vec<String>,
}

/// The messages of a Rust file's text; `file` is how the places name it.
pub fn rust(text: &str, file: &str) -> Vec<Found> {
    let Ok(tokens) = TokenStream::from_str(text) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    walk(
        tokens,
        &Source {
            text,
            file,
            line: 0,
        },
        &mut found,
    );
    found
}

/// What the places and comments are read from.
pub struct Source<'a> {
    /// The file's text.
    pub text: &'a str,
    /// Its path, as the places name it.
    pub file: &'a str,
    /// The line the tokens' first line is in the file, less one.
    pub line: usize,
}

/// The messages of a stream and of every group in it.
pub fn walk(tokens: TokenStream, source: &Source<'_>, found: &mut Vec<Found>) {
    let tokens: Vec<TokenTree> = tokens.into_iter().collect();
    let mut docs: Vec<String> = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let next = |n: usize| tokens.get(at + n);
        if let (
            TokenTree::Ident(ident),
            Some(TokenTree::Punct(bang)),
            Some(TokenTree::Group(group)),
        ) = (token, next(1), next(2))
            && ident == "tr"
            && bang.as_char() == '!'
            && group.delimiter() == Delimiter::Parenthesis
        {
            let line = source.line + ident.span().start().line;
            if let Some(message) = call(group.stream(), source, line) {
                found.push(message);
            }
        }
        if let (TokenTree::Punct(pound), Some(TokenTree::Group(group))) = (token, next(1))
            && pound.as_char() == '#'
            && group.delimiter() == Delimiter::Bracket
        {
            let item = tokens[at + 2..].iter().find_map(|t| match t {
                TokenTree::Ident(ident) => Some(ident.to_string()),
                _ => None,
            });
            let attr = Attribute {
                tokens: group.stream(),
                item,
            };
            attribute(attr, source, &mut docs, found);
            continue;
        }
        if let TokenTree::Group(group) = token {
            walk(group.stream(), source, found);
        }
        if !matches!(token, TokenTree::Group(g) if g.delimiter() == Delimiter::Bracket) {
            docs.clear();
        }
    }
}

/// An attribute's tokens, and the name of the item it is on (its
/// variant, for a choice without a label).
struct Attribute {
    tokens: TokenStream,
    item: Option<String>,
}

/// An attribute: a doc comment kept for the message that follows, a
/// `#[msg(..)]`, or a `#[choice(..)]` (its label).
fn attribute(attr: Attribute, source: &Source<'_>, docs: &mut Vec<String>, found: &mut Vec<Found>) {
    let parts: Vec<TokenTree> = attr.tokens.into_iter().collect();
    match parts.as_slice() {
        [
            TokenTree::Ident(doc),
            TokenTree::Punct(eq),
            TokenTree::Literal(text),
        ] if doc == "doc" && eq.as_char() == '=' => {
            if let Some(text) = string(&TokenTree::Literal(text.clone())) {
                docs.push(text.trim().to_owned());
            }
        }
        [TokenTree::Ident(msg), TokenTree::Group(args)] if msg == "msg" => {
            let line = source.line + msg.span().start().line;
            if let Some(mut message) = msg_args(args.stream(), source, line) {
                message.comments = std::mem::take(docs);
                found.push(message);
            }
        }
        [TokenTree::Ident(choice), TokenTree::Group(args)] if choice == "choice" => {
            let line = source.line + choice.span().start().line;
            let item = attr.item.as_deref().unwrap_or("");
            if let Some(mut message) = choice_label(args.stream(), item) {
                message.place = format!("{}:{line}", source.file);
                message.comments = std::mem::take(docs);
                found.push(message);
            }
        }
        _ => {}
    }
}

/// `tr!`'s arguments: the language, `[ctx = ".."]`, a text and its plural
/// or `id = ".."`.
fn call(tokens: TokenStream, source: &Source<'_>, line: usize) -> Option<Found> {
    let segments = segments(tokens);
    let mut rest = segments.iter().skip(1).peekable();
    let context = rest
        .next_if(|s| keyed(s, "ctx").is_some())
        .and_then(|s| keyed(s, "ctx"));
    let mut found = match rest.next()?.as_slice() {
        segment if keyed(segment, "id").is_some() => {
            let id = keyed(segment, "id")?;
            let counted = rest.any(|s| names(s, "n") || names(s, "count"));
            message(id.clone(), counted.then_some(id), true)
        }
        [literal] => {
            let plural = rest.next().and_then(|s| match s.as_slice() {
                [literal] => string(literal),
                _ => None,
            });
            message(string(literal)?, plural, false)
        }
        _ => return None,
    };
    found.context = context;
    found.place = format!("{}:{line}", source.file);
    found.comments = translators(source.text, line, source);
    Some(found)
}

/// `#[msg(..)]`'s arguments: a text, `id`, `plural`, `ctx`.
fn msg_args(tokens: TokenStream, source: &Source<'_>, line: usize) -> Option<Found> {
    let segments = segments(tokens);
    let text = segments.iter().find_map(|s| match s.as_slice() {
        [literal] => string(literal),
        _ => None,
    });
    let named = |name: &str| segments.iter().find_map(|s| keyed(s, name));
    let mut found = match (text, named("id")) {
        (Some(text), _) => message(text, named("plural"), false),
        (None, Some(id)) => {
            let counted = segments.iter().any(|s| names(s, "count"));
            message(id.clone(), counted.then_some(id), true)
        }
        (None, None) => return None,
    };
    found.context = named("ctx");
    found.place = format!("{}:{line}", source.file);
    Some(found)
}

/// `#[choice("value", "Label", ctx = "..")]`'s label (the variant's name
/// spaced when it gives none, as the derive does); none for
/// `#[choice(other)]`.
fn choice_label(tokens: TokenStream, variant: &str) -> Option<Found> {
    let segments = segments(tokens);
    let [value, rest @ ..] = segments.as_slice() else {
        return None;
    };
    let [value] = value.as_slice() else {
        return None;
    };
    string(value)?;
    let label = rest.first().and_then(|s| match s.as_slice() {
        [literal] => string(literal),
        _ => None,
    });
    let mut found = message(label.unwrap_or_else(|| spaced(variant)), None, false);
    found.context = rest.iter().find_map(|s| keyed(s, "ctx"));
    Some(found)
}

/// `Tarif client` for `TarifClient`: the derive's label of a choice that
/// gives none.
fn spaced(name: &str) -> String {
    let mut out = String::new();
    for (at, c) in name.chars().enumerate() {
        match c.is_uppercase() && at > 0 {
            true => {
                out.push(' ');
                out.extend(c.to_lowercase());
            }
            false => out.push(c),
        }
    }
    out
}

/// A message without its place.
fn message(id: String, plural: Option<String>, is_id: bool) -> Found {
    Found {
        context: None,
        id,
        plural,
        is_id,
        place: String::new(),
        comments: Vec::new(),
    }
}

/// The tokens between top-level commas.
fn segments(tokens: TokenStream) -> Vec<Vec<TokenTree>> {
    let mut out = vec![Vec::new()];
    for token in tokens {
        match &token {
            TokenTree::Punct(p) if p.as_char() == ',' => out.push(Vec::new()),
            _ => out.last_mut().expect("a segment").push(token),
        }
    }
    out
}

/// Whether a segment is `name = …`.
fn names(segment: &[TokenTree], name: &str) -> bool {
    matches!(segment, [TokenTree::Ident(key), TokenTree::Punct(eq), ..] if key == name && eq.as_char() == '=')
}

/// `name = "text"`'s text.
fn keyed(segment: &[TokenTree], name: &str) -> Option<String> {
    match segment {
        [TokenTree::Ident(key), TokenTree::Punct(eq), value]
            if key == name && eq.as_char() == '=' =>
        {
            string(value)
        }
        _ => None,
    }
}

/// A string literal's value (`"…"`, `r#"…"#`).
fn string(token: &TokenTree) -> Option<String> {
    syn::parse2::<syn::LitStr>(TokenStream::from(token.clone()))
        .ok()
        .map(|lit| lit.value())
}

/// The `// Translators:` comment just above the line `line` of the file
/// (from 1, in the source's own text), its lines joined.
fn translators(text: &str, line: usize, source: &Source<'_>) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut above: Vec<String> = Vec::new();
    let mut at = line.saturating_sub(1);
    while at > 0 {
        let Some(comment) = comment_line(lines[at - 1], source) else {
            break;
        };
        above.insert(0, comment);
        at -= 1;
    }
    let first = above
        .iter()
        .position(|l| l.to_lowercase().starts_with("translators:"));
    match first {
        Some(first) => {
            let mut kept = above.split_off(first);
            kept[0] = kept[0]["translators:".len()..].trim().to_owned();
            kept
        }
        None => Vec::new(),
    }
}

/// A comment line's text: `// …` in Rust, `{# … #}` in a template.
fn comment_line(line: &str, source: &Source<'_>) -> Option<String> {
    let line = line.trim();
    if source.file.ends_with(".rs") {
        let text = line.strip_prefix("//")?;
        return (!text.starts_with('/') && !text.starts_with('!')).then(|| text.trim().to_owned());
    }
    let text = line.strip_prefix("{#")?.strip_suffix("#}")?;
    Some(text.trim().to_owned())
}

#[cfg(test)]
mod tests;
