//! Reciprocal Rank Fusion: lists of keys ranked by different searches (a
//! full-text one, a vector one) made into one, by their ranks alone. A
//! key scores `Σ 1 / (k + rank)` over the lists it is in (rank from 1),
//! so a row near the top of both comes first, and a full-text rank and a
//! cosine distance never have to be compared.
//!
//! ```
//! use zeste_query::rrf::fuse;
//! let words = [3, 1, 7]; // the full-text search's order
//! let meaning = [1, 9, 3]; // the vector search's
//! let fused: Vec<i64> = fuse([&words[..], &meaning[..]], 60.0).into_iter().map(|(k, _)| k).collect();
//! assert_eq!(fused, [1, 3, 9, 7]);
//! ```

use std::collections::HashMap;
use std::hash::Hash;

/// The keys of `lists`, best first, each with its score; `k` (60 is the
/// usual) softens the weight of the first ranks. Ties keep the order in
/// which keys were first met.
pub fn fuse<'a, K, L>(lists: L, k: f64) -> Vec<(K, f64)>
where
    K: Eq + Hash + Clone + 'a,
    L: IntoIterator<Item = &'a [K]>,
{
    let mut scores: HashMap<K, (f64, usize)> = HashMap::new();
    let mut seen = 0usize;
    for list in lists {
        for (rank, key) in list.iter().enumerate() {
            let entry = scores.entry(key.clone()).or_insert_with(|| {
                seen += 1;
                (0.0, seen)
            });
            entry.0 += 1.0 / (k + rank as f64 + 1.0);
        }
    }
    let mut fused: Vec<(K, (f64, usize))> = scores.into_iter().collect();
    fused.sort_by(|a, b| b.1.0.total_cmp(&a.1.0).then(a.1.1.cmp(&b.1.1)));
    fused
        .into_iter()
        .map(|(key, (score, _))| (key, score))
        .collect()
}
