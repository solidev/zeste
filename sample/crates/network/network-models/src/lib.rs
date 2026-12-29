//! The network: regions, and the stations in them.

mod image;
mod line;
mod line_grant;
mod note;
mod operator;
mod region;
mod region_grant;
mod region_stats;
mod reply;
mod station;

pub use image::*;
pub use line::*;
pub use line_grant::*;
pub use note::*;
pub use operator::*;
pub use region::*;
pub use region_grant::*;
pub use region_stats::*;
pub use reply::*;
pub use station::*;

/// The tables of this domain.
pub fn schema() -> Vec<zeste::schema::Table> {
    use zeste::schema::Table;
    vec![
        Table::of::<Region>(),
        Table::of::<Station>(),
        Table::of::<Line>(),
        Table::of::<Image>(),
        Table::of::<Note>(),
        Table::of::<Reply>(),
        Table::of::<Operator>(),
        Table::of::<LineGrant>(),
        Table::of::<RegionGrant>(),
    ]
}

zeste::sql_function!(
    /// A name in capitals, without its accents, its blanks single: what
    /// two spellings of one name share (`folded(Station::name())`). A
    /// function of the database, which this domain creates.
    pub folded(Option<String>) -> String
);

/// The migrations of this domain: its tables, change after change.
pub fn migrations() -> zeste::migrations::Domain {
    // PostGIS for the positions and shapes; unaccent for the searches
    // that ignore accents (the lines' names) and for `folded`; pg_trgm
    // for the stations' names by similarity (zeste's feature `trigram`);
    // pgvector for the vector search (zeste's feature `vector`).
    zeste::migrations::domain!("network", schema())
        .extension("postgis")
        .extension("unaccent")
        .extension("pg_trgm")
        .extension("vector")
        .function(folded::FUNCTION, include_str!("../sql/folded.sql"))
        // A materialized view, read as `RegionStats`: made after the
        // tables, its unique index for a refresh that blocks no reader.
        .materialized_view::<RegionStats>(include_str!("../sql/region_stats.sql"), &["region_id"])
}
