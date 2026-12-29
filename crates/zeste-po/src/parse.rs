//! Reading a `.po` file, line by line, as gettext's `msgfmt` does: a
//! mistake is said with its line, never skipped.

use std::fmt;

use crate::catalogue::{Catalogue, Entry};
use crate::strings::quoted;

/// Where a `.po` file stops making sense, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// The line, from 1.
    pub line: usize,
    /// What is wrong there.
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

impl Catalogue {
    /// The entries of a `.po` file's text.
    pub fn parse(text: &str) -> Result<Catalogue, ParseError> {
        let mut parser = Parser::default();
        for (at, line) in text.lines().enumerate() {
            parser.line = at + 1;
            parser
                .read(line.trim_end())
                .map_err(|(line, message)| ParseError { line, message })?;
        }
        parser
            .finish()
            .map_err(|(line, message)| ParseError { line, message })?;
        Ok(Catalogue {
            entries: parser.entries,
        })
    }
}

/// The string a continuation line (`"…"`) adds to.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Field {
    None,
    Context,
    Id,
    Plural,
    Str(usize),
}

/// The file read so far: the entries done, the one being read.
#[derive(Default)]
struct Parser {
    entries: Vec<Entry>,
    current: Option<Building>,
    line: usize,
}

/// An entry being read.
struct Building {
    entry: Entry,
    last: Field,
    has_id: bool,
    has_str: bool,
}

impl Parser {
    /// One line of the file. A mistake is said at this line, or at the
    /// start of the entry it ends.
    fn read(&mut self, line: &str) -> Result<(), (usize, String)> {
        if line.trim().is_empty() {
            return self.finish();
        }
        let at = self.line;
        self.read_text(line).map_err(|why| (at, why))
    }

    /// A line that is not blank.
    fn read_text(&mut self, line: &str) -> Result<(), String> {
        if let Some(rest) = line.strip_prefix("#~") {
            return match rest.trim_start() {
                comment if comment.starts_with('#') => Ok(()),
                keyword => self.keyword(keyword, true),
            };
        }
        if let Some(comment) = line.strip_prefix('#') {
            return self.comment(comment);
        }
        if line.trim_start().starts_with('"') {
            return self.continuation(line);
        }
        self.keyword(line, false)
    }

    /// A comment: `#.`, `#:`, `#,`, `#|` (gettext's previous text,
    /// dropped) or the translator's.
    fn comment(&mut self, comment: &str) -> Result<(), String> {
        if self.current.as_ref().is_some_and(|b| b.has_str) {
            self.finish().map_err(|(_, why)| why)?;
        }
        let entry = &mut self.building().entry;
        let text = |rest: &str| rest.strip_prefix(' ').unwrap_or(rest).to_owned();
        match comment.chars().next() {
            Some('.') => entry.extracted.push(text(&comment[1..])),
            Some(':') => entry
                .references
                .extend(comment[1..].split_whitespace().map(str::to_owned)),
            Some(',') => read_flags(entry, &comment[1..]),
            Some('|') => {}
            _ => entry.comments.push(text(comment)),
        }
        Ok(())
    }

    /// A line starting with a keyword: `msgctxt`, `msgid`, `msgid_plural`,
    /// `msgstr`, `msgstr[N]`.
    fn keyword(&mut self, line: &str, obsolete: bool) -> Result<(), String> {
        let (keyword, rest) = line
            .split_once(|c: char| c.is_whitespace())
            .ok_or_else(|| format!("`{line}`: a keyword and a quoted string were expected"))?;
        let value = quoted(rest)?;
        let starts = matches!(keyword, "msgctxt" | "msgid");
        if starts && self.current.as_ref().is_some_and(|b| b.has_id) {
            self.finish().map_err(|(_, why)| why)?;
        }
        let building = self.building();
        building.entry.obsolete |= obsolete;
        building.last = building.set(keyword, value)?;
        Ok(())
    }

    /// A line that continues the last string.
    fn continuation(&mut self, line: &str) -> Result<(), String> {
        let value = quoted(line)?;
        let Some(building) = self.current.as_mut().filter(|b| b.last != Field::None) else {
            return Err("a string that continues nothing: a keyword was expected".to_owned());
        };
        let entry = &mut building.entry;
        match building.last {
            Field::Context => entry.context.get_or_insert_default().push_str(&value),
            Field::Id => entry.id.push_str(&value),
            Field::Plural => entry.plural.get_or_insert_default().push_str(&value),
            Field::Str(at) => entry.strs[at].push_str(&value),
            Field::None => {}
        }
        Ok(())
    }

    /// The entry being read, started at this line when there is none.
    fn building(&mut self) -> &mut Building {
        let line = self.line;
        self.current.get_or_insert_with(|| Building {
            entry: Entry {
                line,
                ..Entry::default()
            },
            last: Field::None,
            has_id: false,
            has_str: false,
        })
    }

    /// The entry being read, ended: checked and kept.
    fn finish(&mut self) -> Result<(), (usize, String)> {
        let Some(building) = self.current.take() else {
            return Ok(());
        };
        let entry = building.entry;
        if !building.has_id {
            return Err((
                entry.line,
                "comments without an entry: `msgid` was expected".to_owned(),
            ));
        }
        if !building.has_str {
            return Err((
                entry.line,
                format!("`msgid \"{}\"` has no `msgstr`", entry.id),
            ));
        }
        let twice = self
            .entries
            .iter()
            .any(|e| !e.obsolete && !entry.obsolete && e.is(entry.context.as_deref(), &entry.id));
        if twice {
            return Err((entry.line, format!("a second entry for `{}`", entry.id)));
        }
        self.entries.push(entry);
        Ok(())
    }
}

impl Building {
    /// The keyword's string set: the field the next continuation adds to.
    fn set(&mut self, keyword: &str, value: String) -> Result<Field, String> {
        let entry = &mut self.entry;
        match keyword {
            "msgctxt" if !self.has_id => {
                entry.context = Some(value);
                Ok(Field::Context)
            }
            "msgid" => {
                entry.id = value;
                self.has_id = true;
                Ok(Field::Id)
            }
            "msgid_plural" if self.has_id && !self.has_str => {
                entry.plural = Some(value);
                Ok(Field::Plural)
            }
            "msgstr" if self.has_id && entry.plural.is_none() && !self.has_str => {
                entry.strs.push(value);
                self.has_str = true;
                Ok(Field::Str(0))
            }
            "msgstr" if entry.plural.is_some() => {
                Err("a plural's translations are `msgstr[0]`, `msgstr[1]`…".to_owned())
            }
            indexed if indexed.starts_with("msgstr[") => self.form(indexed, value),
            other => Err(format!("`{other}` is not expected here")),
        }
    }

    /// `msgstr[N]`: the next form of a plural.
    fn form(&mut self, keyword: &str, value: String) -> Result<Field, String> {
        let at = keyword
            .strip_prefix("msgstr[")
            .and_then(|rest| rest.strip_suffix(']'))
            .and_then(|n| n.parse::<usize>().ok())
            .ok_or_else(|| format!("`{keyword}` is not a form's keyword (`msgstr[0]`)"))?;
        if self.entry.plural.is_none() {
            return Err(format!("`{keyword}` without `msgid_plural`"));
        }
        if at != self.entry.strs.len() {
            return Err(format!(
                "`{keyword}`: `msgstr[{}]` was expected",
                self.entry.strs.len()
            ));
        }
        self.entry.strs.push(value);
        self.has_str = true;
        Ok(Field::Str(at))
    }
}

/// `#, fuzzy, rust-format`: `fuzzy` apart, the others kept.
fn read_flags(entry: &mut Entry, flags: &str) {
    for flag in flags.split(',').map(str::trim).filter(|f| !f.is_empty()) {
        match flag {
            "fuzzy" => entry.fuzzy = true,
            other => entry.flags.push(other.to_owned()),
        }
    }
}

#[cfg(test)]
mod tests;
