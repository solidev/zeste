//! A table's texts, one by one: to find a link, count the words, rename an
//! image, list what is to be translated. The cells a merge hides are left
//! out: they hold nothing, and a text there would be a mistake.

use zeste_query::i18n::Language;

use crate::cell::Cell;
use crate::check::{Cover, Place};
use crate::html::CellView;
use crate::table::Table;

impl<L: Language> Table<L> {
    /// The texts a reader of `lang` has: the common ones and that
    /// language's, the empty ones left out. Row by row.
    pub fn texts(&self, lang: L) -> impl Iterator<Item = CellView<'_, L>> {
        self.cells().filter_map(move |(row, col, cell)| {
            let text = cell.text(lang).filter(|text| !text.is_empty())?;
            Some(CellView {
                text,
                lang,
                row,
                col,
                is_header: row < self.head,
            })
        })
    }

    /// Every text of every language, to be changed: a common one is given
    /// once.
    pub fn texts_mut(&mut self) -> impl Iterator<Item = &mut String> {
        let cover = Cover::of_right(self);
        let cells = self.rows.iter_mut().enumerate().flat_map(|(row, cells)| {
            let cells = cells.iter_mut().enumerate();
            cells.map(move |(col, cell)| (row, col, cell))
        });
        let shown = cells.filter(move |(row, col, _)| cover.at(*row, *col) != Place::Hidden);
        shown.flat_map(|(_, _, cell)| cell.texts_mut())
    }

    /// The cells to be translated into `lang`, by their row and column
    /// (from 0): those with a text in another language, and none in this
    /// one.
    pub fn untranslated(&self, lang: L) -> impl Iterator<Item = (usize, usize)> {
        let missing = move |cell: &Cell<L>| cell.text(lang).is_none() && !cell.is_empty();
        self.cells()
            .filter(move |(_, _, cell)| missing(cell))
            .map(|(row, col, _)| (row, col))
    }

    /// Every cell, with its row and its column. Those a merge hides are
    /// empty, by the table's rules: nobody above is given one.
    fn cells(&self) -> impl Iterator<Item = (usize, usize, &Cell<L>)> {
        self.rows.iter().enumerate().flat_map(|(row, cells)| {
            let cells = cells.iter().enumerate();
            cells.map(move |(col, cell)| (row, col, cell))
        })
    }
}
