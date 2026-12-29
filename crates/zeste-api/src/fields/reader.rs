//! Reading `fields`, `omit` and `include`: the grammar of the module's
//! doc (`client_details[code,logo_details[url]]`, `labels_details(type=bio)`,
//! `client_details.code`) parsed by a [`Reader`] into [`Item`]s, each a
//! name with its filters and its selection inside; an error is a 400 that
//! says where.

use super::{Item, MAX_DEPTH, MAX_ITEMS};
use crate::Msg;
use crate::error::ApiError;

/// The first item with filters, at any depth, by its name.
pub(super) fn filtered(items: &[Item]) -> Option<&str> {
    items.iter().find_map(|item| {
        if item.filters.is_empty() {
            item.sub.as_deref().and_then(filtered)
        } else {
            Some(item.name.as_str())
        }
    })
}

/// Reads one parameter's value.
pub(super) fn parse(param: &'static str, raw: &str) -> Result<Vec<Item>, ApiError> {
    let mut reader = Reader {
        param,
        raw,
        pos: 0,
        items: 0,
    };
    reader.list(1, None)
}

struct Reader<'a> {
    param: &'static str,
    raw: &'a str,
    pos: usize,
    items: usize,
}

/// The characters a name ends at.
const DELIMITERS: &[u8] = b",[]().;=";

impl Reader<'_> {
    fn error(&self, problem: Msg) -> ApiError {
        let (param, problem) = (self.param.to_owned(), Box::new(problem.into()));
        ApiError::BadRequest(Msg::FieldsSyntax { param, problem }.into())
    }

    fn peek(&self) -> Option<u8> {
        self.raw.as_bytes().get(self.pos).copied()
    }

    fn skip_spaces(&mut self) {
        while self.peek().is_some_and(|b| b.is_ascii_whitespace()) {
            self.pos += 1;
        }
    }

    fn list(&mut self, depth: usize, close: Option<u8>) -> Result<Vec<Item>, ApiError> {
        let mut out = Vec::new();
        loop {
            self.skip_spaces();
            match self.peek() {
                None => {
                    return match close {
                        Some(c) => Err(self.error(Msg::FieldsMissing { c: c as char })),
                        None => Ok(out),
                    };
                }
                Some(b) if Some(b) == close => {
                    self.pos += 1;
                    return Ok(out);
                }
                // Empty items are skipped.
                Some(b',') => {
                    self.pos += 1;
                    continue;
                }
                Some(_) => {}
            }
            out.push(self.item(depth)?);
            self.skip_spaces();
            match self.peek() {
                None | Some(b',') => {}
                Some(b) if Some(b) == close => {}
                Some(b) => return Err(self.error(Msg::FieldsUnexpected { c: b as char })),
            }
        }
    }

    fn item(&mut self, depth: usize) -> Result<Item, ApiError> {
        if depth > MAX_DEPTH {
            return Err(self.error(Msg::FieldsDepth { max: MAX_DEPTH }));
        }
        self.items += 1;
        if self.items > MAX_ITEMS {
            return Err(self.error(Msg::FieldsItems { max: MAX_ITEMS }));
        }
        let start = self.pos;
        while self.peek().is_some_and(|b| !DELIMITERS.contains(&b)) {
            self.pos += 1;
        }
        let name = self.raw[start..self.pos].trim();
        if name.is_empty() {
            return Err(match self.peek() {
                Some(b) => self.error(Msg::FieldsNameBefore { c: b as char }),
                None => self.error(Msg::FieldsName),
            });
        }
        let name = name.to_owned();
        self.skip_spaces();
        let filters = if self.peek() == Some(b'(') {
            self.pos += 1;
            self.filters()?
        } else {
            Vec::new()
        };
        self.skip_spaces();
        let sub = match self.peek() {
            Some(b'.') => {
                self.pos += 1;
                self.skip_spaces();
                Some(vec![self.item(depth + 1)?])
            }
            Some(b'[') => {
                self.pos += 1;
                Some(self.list(depth + 1, Some(b']'))?)
            }
            _ => None,
        };
        Ok(Item { name, filters, sub })
    }

    /// After `(`: `name=value` pairs up to `)`. A value runs to the next `;`
    /// or `)`.
    fn filters(&mut self) -> Result<Vec<(String, String)>, ApiError> {
        let mut out = Vec::new();
        loop {
            self.skip_spaces();
            match self.peek() {
                None => return Err(self.error(Msg::FieldsMissing { c: ')' })),
                Some(b')') => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some(b';') => {
                    self.pos += 1;
                    continue;
                }
                Some(_) => {}
            }
            let start = self.pos;
            while self.peek().is_some_and(|b| b != b';' && b != b')') {
                self.pos += 1;
            }
            let text = self.raw[start..self.pos].trim();
            let Some((name, value)) = text.split_once('=') else {
                return Err(self.error(Msg::FieldsNoEquals {
                    text: text.to_string(),
                }));
            };
            let name = name.trim();
            if name.is_empty() {
                return Err(self.error(Msg::FieldsNoName {
                    text: text.to_string(),
                }));
            }
            out.push((name.to_owned(), value.trim().to_owned()));
        }
    }
}

/// Adds `more` filters to `into`: one filter given two values is an error.
pub(super) fn add_filters(
    into: &mut Vec<(String, String)>,
    more: Vec<(String, String)>,
    path: &str,
) -> Result<(), ApiError> {
    for (name, value) in more {
        match into.iter().find(|(n, _)| *n == name) {
            Some((_, v)) if *v == value => {}
            Some((_, v)) => {
                let msg = crate::Msg::FilterTwice {
                    path: path.to_string(),
                    name: name.to_string(),
                    first: v.to_string(),
                    second: value.to_string(),
                };
                return Err(ApiError::BadRequest(msg.into()));
            }
            None => into.push((name, value)),
        }
    }
    Ok(())
}
