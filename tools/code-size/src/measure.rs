//! Measuring one file: its lines of code, its functions, its documentation.
//!
//! Two passes over the source. `proc_macro2` tokenizes it for the lines of
//! code: the lexer drops comments, and turns `///` and `//!` into `#[doc]`
//! attributes whose spans still point at the comment, which are skipped; so a
//! brace in a string never misleads the count. Then `syn` parses it, and a
//! visitor (`visitor.rs`) finds the functions, the `#[cfg(test)]` items and
//! the `pub` items.

use std::collections::BTreeSet;
use std::str::FromStr;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::visit::Visit;

use visitor::Visitor;

mod visitor;

/// What [`measure`] reads in one file.
#[derive(Debug, Default)]
pub struct Measured {
    /// Lines that hold a token, doc comments and unit tests excluded.
    pub code: usize,
    /// Every line of the file.
    pub total: usize,
    /// Lines of code inside `#[cfg(test)]` items.
    pub test: usize,
    /// The file starts with a `//!`.
    pub inner_doc: bool,
    /// `pub` items (outside tests), documented or not.
    pub pub_items: usize,
    /// The `pub` items without a doc comment, by name.
    pub undocumented: Vec<String>,
    /// Every function, nested ones included.
    pub functions: Vec<Function>,
}

/// One function.
#[derive(Debug)]
pub struct Function {
    /// `Type::method`, `<Type as Trait>::method` or `outer::inner`.
    pub name: String,
    /// The line of its `pub` or `fn`.
    pub line: usize,
    /// Its lines of code, from `pub`/`fn` to the closing brace.
    pub code: usize,
    /// Of those, the lines of the `quote!` its body ends with (0 if none).
    pub in_quote: usize,
    /// It is inside a `#[cfg(test)]` item.
    pub in_test: bool,
}

/// Measures a file's source; `Err` when it does not tokenize or parse.
pub fn measure(src: &str) -> Result<Measured, String> {
    let lines: Vec<&str> = src.lines().collect();
    let tokens = TokenStream::from_str(src).map_err(|e| e.to_string())?;
    let mut code = BTreeSet::new();
    code_lines(tokens, &lines, &mut code);
    let file = syn::parse_file(src).map_err(|e| e.to_string())?;
    let mut visitor = Visitor::default();
    visitor.visit_file(&file);
    let in_test = |l: usize| visitor.tests.iter().any(|(a, b)| (*a..=*b).contains(&l));
    let test = code.iter().filter(|l| in_test(**l)).count();
    let functions = visitor
        .functions
        .iter()
        .map(|found| {
            let (start, end) = found.lines;
            Function {
                name: found.name.clone(),
                line: start,
                code: code.range(start..=end).count(),
                in_quote: found
                    .quote
                    .map_or(0, |(a, b)| code.range(a.max(start)..=b.min(end)).count()),
                in_test: in_test(start),
            }
        })
        .collect();
    Ok(Measured {
        code: code.len() - test,
        total: lines.len(),
        test,
        inner_doc: file.attrs.iter().any(|a| a.path().is_ident("doc")),
        pub_items: visitor.pub_items,
        undocumented: visitor.undocumented,
        functions,
    })
}

/// Marks every line that holds a token, skipping the `#[doc]` attributes that
/// are comments in the source (an explicit `#[doc = …]` counts as code).
fn code_lines(tokens: TokenStream, lines: &[&str], out: &mut BTreeSet<usize>) {
    let tokens: Vec<TokenTree> = tokens.into_iter().collect();
    let mut i = 0;
    while i < tokens.len() {
        if let Some(next) = doc_comment_end(&tokens, i, lines) {
            i = next;
            continue;
        }
        match &tokens[i] {
            TokenTree::Group(g) => {
                out.insert(g.span_open().start().line);
                out.insert(g.span_close().end().line);
                code_lines(g.stream(), lines, out);
            }
            t => out.extend(t.span().start().line..=t.span().end().line),
        }
        i += 1;
    }
}

/// When `tokens[i]` starts a doc comment (`#`, maybe `!`, then `[…]`, the `#`
/// written as `//` or `/*` in the source), the index after it.
fn doc_comment_end(tokens: &[TokenTree], i: usize, lines: &[&str]) -> Option<usize> {
    let TokenTree::Punct(p) = &tokens[i] else {
        return None;
    };
    let start = p.span().start();
    let rest: String = lines
        .get(start.line - 1)?
        .chars()
        .skip(start.column)
        .collect();
    if p.as_char() != '#' || !(rest.starts_with("//") || rest.starts_with("/*")) {
        return None;
    }
    let mut j = i + 1;
    if matches!(tokens.get(j), Some(TokenTree::Punct(b)) if b.as_char() == '!') {
        j += 1;
    }
    match tokens.get(j) {
        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Bracket => Some(j + 1),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
