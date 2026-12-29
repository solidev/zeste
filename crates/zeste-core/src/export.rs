//! Lists exported as xlsx (feature `xlsx`), with styles.
//!
//! ```ignore
//! # // from: examples/api/src/lib.rs#exports
//! .with(Xlsx::new().style("count", Style::new().bold().number_format("0")))
//! .with(Csv::excel())
//! ```
//!
//! `GET /stations?format=xlsx`, or `Accept: application/xlsx` (what a real Django application's
//! front end sends),
//! or the registered type: the list as a workbook of one sheet, its header
//! frozen and filtered. See [`zeste::api::export`](crate::api::export) for
//! the columns.

use std::collections::HashMap;

use rust_xlsxwriter::{
    Color, Format as Look, FormatAlign, FormatBorder, Formula, Url, Workbook, Worksheet, XlsxError,
};

use crate::api::export::{Cell, Format, Sheet};
use crate::api::{Plugin, Setup};

mod serial;
use serial::Serial;

/// How a cell or a header looks: a named style an export's columns name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Style {
    /// Bold text.
    pub bold: bool,
    /// Italic text.
    pub italic: bool,
    /// The font's size, in points; Excel's (11) without it.
    pub size: Option<f64>,
    /// The text's color, `0xRRGGBB`.
    pub color: Option<u32>,
    /// The cell's fill, `0xRRGGBB`; none without it.
    pub background: Option<u32>,
    /// The text's alignment; Excel's (by the value's kind) without it.
    pub align: Option<Align>,
    /// The text wrapped in its cell.
    pub wrap: bool,
    /// A thin border around the cell.
    pub border: bool,
    /// Excel's number format: `0.00`, `#,##0 €`, `dd/mm/yyyy`.
    pub number_format: Option<String>,
}

/// Where a cell's text sits, across the cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// Against the left edge.
    Left,
    /// In the middle.
    Center,
    /// Against the right edge.
    Right,
}

impl Style {
    /// A style that changes nothing: Excel's look, until a method below
    /// sets something.
    pub fn new() -> Style {
        Style::default()
    }

    /// Bold text; not bold by default.
    pub fn bold(mut self) -> Style {
        self.bold = true;
        self
    }

    /// Italic text; not italic by default.
    pub fn italic(mut self) -> Style {
        self.italic = true;
        self
    }

    /// The font's size, in points; Excel's (11) by default.
    pub fn size(mut self, size: f64) -> Style {
        self.size = Some(size);
        self
    }

    /// The text's color, `0xRRGGBB`; Excel's (black) by default.
    pub fn color(mut self, rgb: u32) -> Style {
        self.color = Some(rgb);
        self
    }

    /// The cell's fill, `0xRRGGBB`; none by default.
    pub fn background(mut self, rgb: u32) -> Style {
        self.background = Some(rgb);
        self
    }

    /// The text's alignment; Excel's, by the value's kind, by default.
    pub fn align(mut self, align: Align) -> Style {
        self.align = Some(align);
        self
    }

    /// The text wrapped in its cell; on one line by default.
    pub fn wrap(mut self) -> Style {
        self.wrap = true;
        self
    }

    /// A thin border around the cell; none by default.
    pub fn border(mut self) -> Style {
        self.border = true;
        self
    }

    /// Excel's number format (`0.00`, `#,##0 €`, `dd/mm/yyyy`); for a
    /// date, the export's date format by default ([`Xlsx::date_formats`]).
    pub fn number_format(mut self, format: &str) -> Style {
        self.number_format = Some(format.to_owned());
        self
    }

    /// The style as rust_xlsxwriter's format; `number_format` when the
    /// style has none of its own.
    fn look(&self, number_format: Option<&str>) -> Look {
        let mut look = Look::new();
        if self.bold {
            look = look.set_bold();
        }
        if self.italic {
            look = look.set_italic();
        }
        if let Some(size) = self.size {
            look = look.set_font_size(size);
        }
        if let Some(rgb) = self.color {
            look = look.set_font_color(Color::RGB(rgb));
        }
        if let Some(rgb) = self.background {
            look = look.set_background_color(Color::RGB(rgb));
        }
        if let Some(align) = self.align {
            look = look.set_align(match align {
                Align::Left => FormatAlign::Left,
                Align::Center => FormatAlign::Center,
                Align::Right => FormatAlign::Right,
            });
        }
        if self.wrap {
            look = look.set_text_wrap();
        }
        if self.border {
            look = look.set_border(FormatBorder::Thin);
        }
        if let Some(format) = self.number_format.as_deref().or(number_format) {
            look = look.set_num_format(format);
        }
        look
    }
}

/// The xlsx format: see the [module](self).
#[derive(Clone)]
pub struct Xlsx {
    styles: HashMap<String, Style>,
    date_format: String,
    datetime_format: String,
}

impl Default for Xlsx {
    fn default() -> Self {
        Xlsx::new()
    }
}

/// The style of a header without one of its own.
pub const HEADER: &str = "header";

impl Xlsx {
    /// The format with one style, `header` (bold, on light grey, bordered),
    /// and the dates as `yyyy-mm-dd` and `yyyy-mm-dd hh:mm:ss`.
    pub fn new() -> Xlsx {
        Xlsx {
            styles: HashMap::from([(
                HEADER.to_owned(),
                Style::new().bold().background(0xDDDDDD).border(),
            )]),
            date_format: "yyyy-mm-dd".to_owned(),
            datetime_format: "yyyy-mm-dd hh:mm:ss".to_owned(),
        }
    }

    /// A named style; `header` is the headers' default.
    pub fn style(mut self, name: &str, style: Style) -> Xlsx {
        self.styles.insert(name.to_owned(), style);
        self
    }

    /// The number formats of dates and times (Excel's: `dd/mm/yyyy`).
    pub fn date_formats(mut self, date: &str, datetime: &str) -> Xlsx {
        self.date_format = date.to_owned();
        self.datetime_format = datetime.to_owned();
        self
    }

    /// The look of the style named `style` (none: Excel's), with
    /// `number_format` unless the style has one.
    fn look(&self, style: Option<&str>, number_format: Option<&str>) -> Look {
        match style.and_then(|s| self.styles.get(s)) {
            Some(style) => style.look(number_format),
            None => Style::new().look(number_format),
        }
    }
}

/// What Excel accepts as a sheet's name: 31 characters, none of `[]:*?/\`.
fn sheet_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if "[]:*?/\\".contains(c) { '_' } else { c })
        .take(31)
        .collect();
    match name.trim().is_empty() {
        true => "Sheet1".to_owned(),
        false => name,
    }
}

impl Format for Xlsx {
    fn name(&self) -> &'static str {
        "xlsx"
    }

    fn media_types(&self) -> &[&'static str] {
        &[
            "application/xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ]
    }

    fn content_type(&self) -> &'static str {
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    }

    fn extension(&self) -> &'static str {
        "xlsx"
    }

    fn write(&self, sheet: &Sheet) -> Result<Vec<u8>, String> {
        let mut workbook = Workbook::new();
        // Rows are written in order: a large export stays small in memory.
        let worksheet = workbook.add_worksheet_with_constant_memory().map_err(e)?;
        worksheet.set_name(sheet_name(&sheet.name)).map_err(e)?;
        self.headers(worksheet, sheet)?;
        self.rows(worksheet, sheet)?;
        if !sheet.columns.is_empty() {
            worksheet.set_freeze_panes(1, 0).map_err(e)?;
            worksheet
                .autofilter(
                    0,
                    0,
                    sheet.rows.len() as u32,
                    sheet.columns.len() as u16 - 1,
                )
                .map_err(e)?;
        }
        workbook.save_to_buffer().map_err(e)
    }
}

/// How a time of day is shown.
const TIME_FORMAT: &str = "hh:mm:ss";

/// How a duration is shown: its hours past a day (`26:30:00`).
const DURATION_FORMAT: &str = "[h]:mm:ss";

/// An error of rust_xlsxwriter, in words.
fn e(error: XlsxError) -> String {
    error.to_string()
}

impl Xlsx {
    /// The first row: each column's label in its header style, and the
    /// column's width (its own, or the label's, between 10 and 50).
    fn headers(&self, worksheet: &mut Worksheet, sheet: &Sheet) -> Result<(), String> {
        for (col, column) in sheet.columns.iter().enumerate() {
            let col = col as u16;
            let header = self.look(Some(column.header_style.as_deref().unwrap_or(HEADER)), None);
            worksheet
                .write_string_with_format(0, col, &column.label, &header)
                .map_err(e)?;
            let width = column
                .width
                .unwrap_or_else(|| (column.label.chars().count() as f64 + 2.0).clamp(10.0, 50.0));
            worksheet.set_column_width(col, width).map_err(e)?;
        }
        Ok(())
    }

    /// The rows, below the headers, each cell in its column's style.
    fn rows(&self, worksheet: &mut Worksheet, sheet: &Sheet) -> Result<(), String> {
        // One look per column and kind of cell, made once.
        let mut looks: HashMap<(usize, u8), Look> = HashMap::new();
        for (i, row) in sheet.rows.iter().enumerate() {
            let r = i as u32 + 1;
            for (col, cell) in row.iter().enumerate() {
                let style = sheet
                    .columns
                    .get(col)
                    .and_then(|column| column.style.as_deref());
                let (kind, number_format) = match cell {
                    Cell::Date(_) => (1, Some(self.date_format.as_str())),
                    Cell::DateTime(_) => (2, Some(self.datetime_format.as_str())),
                    Cell::Time(_) => (3, Some(TIME_FORMAT)),
                    Cell::Duration(_) => (4, Some(DURATION_FORMAT)),
                    _ => (0, None),
                };
                let look = looks
                    .entry((col, kind))
                    .or_insert_with(|| self.look(style, number_format))
                    .clone();
                write_cell(worksheet, (r, col as u16), cell, &look, style.is_some())?;
            }
        }
        Ok(())
    }
}

/// A cell at `(r, c)`, as its kind is written; an empty one only when its
/// column has a style (`styled`) to show.
fn write_cell(
    worksheet: &mut Worksheet,
    (r, c): (u32, u16),
    cell: &Cell,
    look: &Look,
    styled: bool,
) -> Result<(), String> {
    match cell {
        Cell::Empty => {
            if styled {
                worksheet.write_blank(r, c, look).map_err(e)?;
            }
        }
        Cell::Text(t) => {
            worksheet
                .write_string_with_format(r, c, t, look)
                .map_err(e)?;
        }
        Cell::Int(n) => {
            worksheet
                .write_number_with_format(r, c, *n as f64, look)
                .map_err(e)?;
        }
        Cell::Number(n) => {
            worksheet
                .write_number_with_format(r, c, *n, look)
                .map_err(e)?;
        }
        Cell::Bool(b) => {
            worksheet
                .write_boolean_with_format(r, c, *b, look)
                .map_err(e)?;
        }
        Cell::Date(d) => {
            worksheet
                .write_datetime_with_format(r, c, Serial::from(*d), look)
                .map_err(e)?;
        }
        Cell::DateTime(t) => {
            worksheet
                .write_datetime_with_format(r, c, Serial::from(*t), look)
                .map_err(e)?;
        }
        Cell::Time(t) => {
            worksheet
                .write_datetime_with_format(r, c, Serial::from(*t), look)
                .map_err(e)?;
        }
        Cell::Duration(d) => {
            // A spreadsheet's duration is a number of days.
            let days = d.as_microseconds() as f64 / 86_400_000_000.0;
            worksheet
                .write_number_with_format(r, c, days, look)
                .map_err(e)?;
        }
        Cell::Link { url, text } => {
            worksheet
                .write_url_with_format(r, c, Url::new(url.as_str()).set_text(text), look)
                .map_err(e)?;
        }
        Cell::Formula(f) => {
            worksheet
                .write_formula_with_format(r, c, Formula::new(format!("={f}")), look)
                .map_err(e)?;
        }
    }
    Ok(())
}

impl Plugin for Xlsx {
    fn install(self, setup: &mut Setup<'_>) {
        setup.format(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::export::SheetColumn;

    #[test]
    fn a_workbook() {
        let column = |key: &str, style: Option<&str>| SheetColumn {
            key: key.into(),
            label: key.into(),
            width: None,
            style: style.map(str::to_owned),
            header_style: None,
        };
        let sheet = Sheet {
            name: "Stations: [all]".into(),
            columns: vec![
                column("name", None),
                column("opened", Some("money")),
                column("photo", None),
            ],
            rows: vec![vec![
                Cell::Text("Brest".into()),
                Cell::Date(jiff::civil::date(1865, 4, 25)),
                Cell::link("https://example.org/a.png", "a.png"),
            ]],
        };
        let bytes = Xlsx::new()
            .style("money", Style::new().number_format("0.00"))
            .write(&sheet)
            .unwrap();
        // A zip.
        assert_eq!(&bytes[..2], b"PK");
        assert_eq!(sheet_name("Stations: [all]"), "Stations_ _all_");
        assert_eq!(sheet_name(&"x".repeat(40)).len(), 31);
    }
}
