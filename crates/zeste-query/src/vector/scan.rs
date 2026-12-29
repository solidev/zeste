//! How a vector index is scanned, for one read: pgvector's settings, set
//! with `SET LOCAL` in the read's transaction (zeste opens one when the
//! read is not in one), so they end with it.
//!
//! ```ignore
//! # // from: examples/queries/src/searching.rs#vector-scan
//! let readable = Query::<Article>::new().filter(Article::granted(user, Access::Read));
//! let query = Query::<Chunk>::new()
//!     .filter(Chunk::article_id().in_sub(readable.select(Article::id())))
//!     .order_by([Chunk::embedding().cosine_distance(&near).asc()])
//!     .limit(20)
//!     .vector_scan(
//!         VectorScan::hnsw()
//!             .ef_search(100)
//!             .iterative(Iterative::Relaxed),
//!     );
//! ```
//!
//! An index finds the nearest rows first and the query's filters run on
//! what it found: a filter that keeps few rows (a user's rights, a
//! project) leaves a short list. An iterative scan goes on until the
//! `limit` is reached, or its own limit (`max_scan_tuples`,
//! `max_probes`).

/// How an iterative scan orders what it finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Iterative {
    /// In the order of the distance, exactly (`strict_order`, HNSW only).
    Strict,
    /// Nearly in that order, faster (`relaxed_order`): order again by the
    /// distance outside (a subquery) when the exact order matters.
    Relaxed,
}

/// The settings of a vector index's scan: [`VectorScan::hnsw`] or
/// [`VectorScan::ivfflat`], then the knobs of that index.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VectorScan {
    settings: Vec<(&'static str, String)>,
}

impl VectorScan {
    /// An HNSW index's scan.
    pub fn hnsw() -> Hnsw {
        Hnsw(VectorScan::default())
    }

    /// An IVFFlat index's scan.
    pub fn ivfflat() -> IvfFlat {
        IvfFlat(VectorScan::default())
    }

    fn set(mut self, name: &'static str, value: impl ToString) -> Self {
        self.settings.push((name, value.to_string()));
        self
    }
}

/// An HNSW index's scan: [`VectorScan::hnsw`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hnsw(VectorScan);

impl Hnsw {
    /// The candidates kept while searching (`hnsw.ef_search`, 40 by
    /// default): more finds more of the true nearest, slower. At least the
    /// query's `limit`.
    pub fn ef_search(self, n: u32) -> Self {
        Hnsw(self.0.set("hnsw.ef_search", n))
    }

    /// Goes on scanning until the query's `limit` is reached after its
    /// filters (`hnsw.iterative_scan`).
    pub fn iterative(self, order: Iterative) -> Self {
        let order = match order {
            Iterative::Strict => "strict_order",
            Iterative::Relaxed => "relaxed_order",
        };
        Hnsw(self.0.set("hnsw.iterative_scan", order))
    }

    /// At most `n` rows visited by an iterative scan
    /// (`hnsw.max_scan_tuples`, 20,000 by default).
    pub fn max_scan_tuples(self, n: u32) -> Self {
        Hnsw(self.0.set("hnsw.max_scan_tuples", n))
    }
}

/// An IVFFlat index's scan: [`VectorScan::ivfflat`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IvfFlat(VectorScan);

impl IvfFlat {
    /// The lists searched (`ivfflat.probes`, 1 by default): more finds more
    /// of the true nearest, slower; about the square root of the index's
    /// `lists` is usual.
    pub fn probes(self, n: u32) -> Self {
        IvfFlat(self.0.set("ivfflat.probes", n))
    }

    /// Goes on probing until the query's `limit` is reached after its
    /// filters (`ivfflat.iterative_scan = relaxed_order`: IVFFlat has no
    /// strict order).
    pub fn iterative(self) -> Self {
        IvfFlat(self.0.set("ivfflat.iterative_scan", "relaxed_order"))
    }

    /// At most `n` lists probed by an iterative scan (`ivfflat.max_probes`).
    pub fn max_probes(self, n: u32) -> Self {
        IvfFlat(self.0.set("ivfflat.max_probes", n))
    }
}

/// What `Query::vector_scan` takes: an [`Hnsw`] or [`IvfFlat`] scan, with
/// zeste's feature `vector`.
#[diagnostic::on_unimplemented(
    message = "a vector index's scan needs zeste's feature `vector`: `zeste = {{ version = \"…\", features = [\"vector\"] }}`",
    label = "`vector_scan` sets pgvector's settings"
)]
pub trait ScanSettings {
    /// The settings, name and value.
    fn settings(self) -> Vec<(&'static str, String)>;
}

#[cfg(feature = "vector")]
impl ScanSettings for Hnsw {
    fn settings(self) -> Vec<(&'static str, String)> {
        self.0.settings
    }
}

#[cfg(feature = "vector")]
impl ScanSettings for IvfFlat {
    fn settings(self) -> Vec<(&'static str, String)> {
        self.0.settings
    }
}
