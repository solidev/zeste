//! A table's HTML: `<thead>` and `<tbody>`, `scope`, `colspan`,
//! `rowspan`, the columns' alignment as classes, no inline style.

use std::borrow::Cow;
use std::fmt::Write;

use zeste_query::i18n::{Langs, Language};

use crate::cell::Cell;
use crate::check::{Cover, Place};
use crate::table::{Align, Table};

/// A cell to show, or to read: what [`Table::html_with`] gives the
/// application's function, and [`Table::texts`] each text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct CellView<'a, L> {
    /// Its text, as it was written: not escaped.
    pub text: &'a str,
    /// The language of this text: another than the one asked for when it is
    /// not translated.
    pub lang: L,
    /// Its row, from 0, the header's included.
    pub row: usize,
    /// Its column, from 0.
    pub col: usize,
    /// It is in the header.
    pub is_header: bool,
}

impl<'a, L> CellView<'a, L> {
    /// Its text, safe in HTML: in an element or in an attribute.
    pub fn escaped(&self) -> Cow<'a, str> {
        escaped(self.text)
    }
}

impl<L: Language> Table<L> {
    /// Its HTML, each cell's text escaped. A cell without a text in `langs`
    /// (`Lang::En`, or a request's `Langs`) shows the master's, or else the
    /// one it has.
    pub fn html(&self, langs: impl Into<Langs<L>>) -> String {
        self.html_with(langs, |cell| cell.escaped().into_owned())
    }

    /// Its HTML, each cell's by `cell`: Markdown, a link… **What it answers
    /// is written as it is**: escaping what the text holds is its work
    /// ([`CellView::escaped`]).
    pub fn html_with(
        &self,
        langs: impl Into<Langs<L>>,
        cell: impl FnMut(CellView<'_, L>) -> String,
    ) -> String {
        let mut writer = Writer {
            table: self,
            cover: Cover::of_right(self),
            langs: langs.into(),
            cell,
            out: String::new(),
        };
        writer.table();
        writer.out
    }
}

/// `text`, safe in an element and in an attribute.
fn escaped(text: &str) -> Cow<'_, str> {
    if !text.contains(['&', '<', '>', '"', '\'']) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    Cow::Owned(out)
}

/// The text to show: the first of `langs` there is, else any.
fn shown<'a, L: Language>(cell: &'a Cell<L>, langs: &Langs<L>) -> (L, &'a str) {
    let asked = langs.first();
    match cell {
        Cell::Common(text) => (asked, text),
        Cell::By(texts) => langs
            .iter()
            .find_map(|lang| Some((lang, texts.get(lang)?)))
            .or_else(|| texts.iter().next())
            .unwrap_or((asked, "")),
    }
}

/// What the HTML is written with.
struct Writer<'a, L, F> {
    table: &'a Table<L>,
    cover: Cover,
    langs: Langs<L>,
    cell: F,
    out: String,
}

impl<L: Language, F: FnMut(CellView<'_, L>) -> String> Writer<'_, L, F> {
    fn table(&mut self) {
        let (head, rows) = (self.table.head, self.table.rows.len());
        self.out.push_str("<table>\n");
        self.widths();
        self.group("thead", 0..head);
        self.group("tbody", head..rows);
        self.out.push_str("</table>\n");
    }

    /// The columns' widths, when one has any.
    fn widths(&mut self) {
        if self.table.columns.iter().all(|c| c.width.is_none()) {
            return;
        }
        self.out.push_str("<colgroup>");
        for column in &self.table.columns {
            match column.width {
                // Writing to a `String` does not fail.
                Some(width) => _ = write!(self.out, "<col width=\"{width}%\">"),
                None => self.out.push_str("<col>"),
            }
        }
        self.out.push_str("</colgroup>\n");
    }

    /// The header or the body; nothing without a row.
    fn group(&mut self, name: &str, rows: std::ops::Range<usize>) {
        if rows.is_empty() {
            return;
        }
        _ = writeln!(self.out, "<{name}>");
        for row in rows {
            self.out.push_str("<tr>");
            for col in 0..self.table.width() {
                self.cell(row, col);
            }
            self.out.push_str("</tr>\n");
        }
        _ = writeln!(self.out, "</{name}>");
    }

    /// A cell, unless a merge hides it.
    fn cell(&mut self, row: usize, col: usize) {
        let (rows, cols) = match self.cover.at(row, col) {
            Place::Hidden => return,
            Place::Alone => (1, 1),
            Place::First { rows, cols } => (rows, cols),
        };
        let is_header = row < self.table.head;
        let tag = if is_header { "th" } else { "td" };
        _ = write!(self.out, "<{tag}");
        if is_header {
            let scope = if cols > 1 { "colgroup" } else { "col" };
            _ = write!(self.out, " scope=\"{scope}\"");
        }
        for (name, count) in [("colspan", cols), ("rowspan", rows)] {
            if count > 1 {
                _ = write!(self.out, " {name}=\"{count}\"");
            }
        }
        match self.table.columns.get(col).and_then(|c| c.align) {
            None | Some(Align::Left) => {}
            Some(align) => _ = write!(self.out, " class=\"align-{}\"", align.name()),
        }
        let (lang, text) = shown(&self.table.rows[row][col], &self.langs);
        let html = (self.cell)(CellView {
            text,
            lang,
            row,
            col,
            is_header,
        });
        _ = write!(self.out, ">{html}</{tag}>");
    }
}
