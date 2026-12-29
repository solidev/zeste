//! The railway's tables and its library's, a file per table.

mod article;
mod chunk;
mod journey;
mod region;
mod reservation;
mod station;
mod train;
mod wagon;

pub use article::{Access, Article, ArticleGrant, ArticleGrantId, ArticleId, normalize_text};
pub use chunk::{Chunk, ChunkId};
pub use journey::{Journey, JourneyColumn, JourneyId};
pub use region::{Region, RegionId};
pub use reservation::{Reservation, ReservationColumn, ReservationId, ReservationUnique};
pub use station::{Facilities, RecordStatus, Station, StationColumn, StationId, StationUnique};
pub use train::{Train, TrainId};
pub use wagon::{Wagon, WagonId};

use zeste::schema::Table;

/// Every table, for the migrations.
pub fn schema() -> Vec<Table> {
    vec![
        Table::of::<Region>(),
        Table::of::<Station>(),
        Table::of::<Train>(),
        Table::of::<Wagon>(),
        Table::of::<Journey>(),
        Table::of::<Reservation>(),
        Table::of::<Article>(),
        Table::of::<ArticleGrant>(),
        Table::of::<Chunk>(),
    ]
}

/// The migrations of those tables, and what the database needs besides:
/// `unaccent` for the function, `vector` for the chunks.
// ANCHOR: migrations
pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("railway", schema())
        .extension("unaccent")
        .extension("vector")
        .function(
            normalize_text::FUNCTION,
            include_str!("../../sql/normalize_text.sql"),
        )
}
// ANCHOR_END: migrations
