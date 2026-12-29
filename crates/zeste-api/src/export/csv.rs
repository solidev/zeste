//! CSV ([`Csv`]): written whole or as its rows come.

use super::{Cell, Format, Sheet, SheetColumn, StreamWriter};

/// CSV: `,` and RFC 4180's quoting, a header line; `;` and a byte-order
/// mark for Excel in French (`Csv::excel()`).
pub struct Csv {
    separator: char,
    bom: bool,
}

impl Default for Csv {
    fn default() -> Self {
        Csv::new()
    }
}

impl Csv {
    /// CSV as RFC 4180 writes it: `,`, no byte-order mark.
    pub fn new() -> Csv {
        Csv {
            separator: ',',
            bom: false,
        }
    }

    /// `;` and a UTF-8 byte-order mark: what Excel opens right in a French
    /// locale.
    pub fn excel() -> Csv {
        Csv {
            separator: ';',
            bom: true,
        }
    }

    fn writer(&self) -> CsvWriter {
        CsvWriter {
            separator: self.separator,
            bom: self.bom,
        }
    }
}

impl Format for Csv {
    fn name(&self) -> &'static str {
        "csv"
    }

    fn media_types(&self) -> &[&'static str] {
        &["text/csv"]
    }

    fn content_type(&self) -> &'static str {
        "text/csv; charset=utf-8"
    }

    fn extension(&self) -> &'static str {
        "csv"
    }

    fn write(&self, sheet: &Sheet) -> Result<Vec<u8>, String> {
        // The same bytes as the stream's, written at once.
        let mut writer = self.writer();
        let mut out = writer.header(&sheet.columns);
        out.extend(writer.rows(&sheet.rows));
        out.extend(writer.end());
        Ok(out)
    }

    fn stream(&self) -> Option<Box<dyn StreamWriter>> {
        Some(Box::new(self.writer()))
    }
}

/// CSV written as its rows come: a line each.
struct CsvWriter {
    separator: char,
    bom: bool,
}

impl CsvWriter {
    fn field(&self, text: &str) -> String {
        if text.contains([self.separator, '"', '\n', '\r']) {
            format!("\"{}\"", text.replace('"', "\"\""))
        } else {
            text.to_owned()
        }
    }

    /// One line, ended by CRLF (RFC 4180).
    fn line(&self, cells: impl Iterator<Item = String>, out: &mut String) {
        let fields: Vec<String> = cells.map(|cell| self.field(&cell)).collect();
        out.push_str(&fields.join(&self.separator.to_string()));
        out.push_str("\r\n");
    }
}

impl StreamWriter for CsvWriter {
    fn header(&mut self, columns: &[SheetColumn]) -> Vec<u8> {
        let mut out = String::new();
        if self.bom {
            out.push('\u{feff}');
        }
        self.line(columns.iter().map(|c| c.label.clone()), &mut out);
        out.into_bytes()
    }

    fn rows(&mut self, rows: &[Vec<Cell>]) -> Vec<u8> {
        let mut out = String::new();
        for row in rows {
            self.line(row.iter().map(Cell::text), &mut out);
        }
        out.into_bytes()
    }
}

impl crate::plugin::Plugin for Csv {
    fn install(self, setup: &mut crate::plugin::Setup<'_>) {
        setup.format(self);
    }
}
