//! A model read partially, as a type of its own: [`Partial`].

use std::ops::Deref;

use zeste_query::Model;

use super::Db;
use crate::Error;

/// A model of which only some columns were read
/// ([`Db::all_partial`]): the others hold their type's default value
/// (`""`, `0`, `None`), not the row's.
///
/// It reads as its model (`station.name`), and cannot be written as one:
/// `save` would write those defaults over the row, and does not compile.
///
/// ```ignore
/// # // from: examples/queries/src/reading.rs#partial
/// let light = db
///     .all_partial(&query, (Station::id(), Station::name()))
///     .await?;
///
/// # // from: examples/queries/src/reading.rs#partial-use
/// // Each is a Partial<Station>: read as a station, written by the
/// // columns it read, or completed.
/// let Some(mut station) = light.into_iter().next() else {
///     return Ok(None);
/// };
/// println!("{} becomes {name}", station.name);
/// station.change(|s| s.name = name.into());
/// station.update(db, &[StationColumn::Name]).await?;
/// let whole: Station = station.complete(db).await?;
/// ```
#[derive(Debug, Clone)]
pub struct Partial<M> {
    model: M,
    present: Vec<&'static str>,
}

/// What [`Partial`] asks of its model to write and to read it again. The
/// `Model` derive writes it; never by hand.
#[doc(hidden)]
#[allow(async_fn_in_trait)]
pub trait PartialModel: Sized {
    /// The model's enum of the columns an update writes.
    type Column: Copy;
    /// The column's name in the table.
    fn column_name(column: Self::Column) -> &'static str;
    /// Writes these columns of the row (`UPDATE … SET`), and no other.
    async fn update_columns(&mut self, db: &Db, columns: &[Self::Column]) -> Result<(), Error>;
    /// Reads the whole row again, every column filled.
    async fn read_again(&mut self, db: &Db) -> Result<(), Error>;
}

impl<M> Partial<M> {
    /// For what reads rows (`Db::all_partial`): a model and the columns
    /// it holds.
    #[doc(hidden)]
    pub fn new_unchecked(model: M, present: &[&'static str]) -> Self {
        Partial {
            model,
            present: present.to_vec(),
        }
    }

    /// The columns that were read, the key among them.
    pub fn present(&self) -> &[&'static str] {
        &self.present
    }

    /// Changes the model, before an [`Partial::update`] of what changed.
    pub fn change(&mut self, change: impl FnOnce(&mut M)) {
        change(&mut self.model);
    }

    /// The model as it is, the defaults of what was not read included:
    /// for code that only reads the columns it asked for, as a serializer
    /// does. Nothing then tells it from a whole one.
    pub fn into_inner_unchecked(self) -> M {
        self.model
    }
}

impl<M: Model + PartialModel> Partial<M> {
    /// Writes these columns, as the model's `update` does (behaviours,
    /// hooks), then reads the whole row: every column is then present.
    /// A column that was not read is refused, and nothing is written.
    pub async fn update(&mut self, db: &Db, columns: &[M::Column]) -> Result<(), Error> {
        for column in columns {
            let name = M::column_name(*column);
            if !self.present.contains(&name) {
                return Err(Error::Query(zeste_query::Error::Unsupported(format!(
                    "`{name}` was not read by this partial `{}` ({}): updating it would write \
                     its type's default value over the row's",
                    M::TABLE,
                    self.present.join(", ")
                ))));
            }
        }
        self.model.update_columns(db, columns).await?;
        self.present = M::COLUMNS.to_vec();
        Ok(())
    }

    /// Reads the whole row: the model itself.
    pub async fn complete(mut self, db: &Db) -> Result<M, Error> {
        self.model.read_again(db).await?;
        Ok(self.model)
    }
}

/// Reading: `partial.name`. There is no `DerefMut`: what writes a model
/// whole (`save`, `save_raw`, `update_raw`) asks for one, and does not
/// compile on a partial model.
impl<M> Deref for Partial<M> {
    type Target = M;

    fn deref(&self) -> &M {
        &self.model
    }
}
