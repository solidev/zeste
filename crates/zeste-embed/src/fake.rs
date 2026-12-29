//! [`Fake`]: a vector from a text's words, for tests and development.

use zeste::api::BoxFuture;

use super::{EmbedError, Embedder};

/// Vectors made from the words of a text, without a model: each word
/// adds to the places its hash names, then the vector is normalized. Two
/// texts that share words are close, one with none in common far: enough
/// for a test to order rows, never a meaning. `ZESTE_EMBED_URL=fake:?dimensions=8`.
#[derive(Debug, Clone)]
pub struct Fake {
    dimensions: usize,
}

impl Fake {
    /// Vectors of `dimensions` values.
    pub fn new(dimensions: usize) -> Fake {
        Fake {
            dimensions: dimensions.max(1),
        }
    }

    /// The vector of one text.
    pub fn vector(&self, text: &str) -> Vec<f32> {
        let mut out = vec![0.0f32; self.dimensions];
        for word in text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
        {
            // FNV-1a: the same places for the same word, in any process.
            let hash = word
                .to_lowercase()
                .bytes()
                .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                    (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
                });
            let at = (hash % self.dimensions as u64) as usize;
            out[at] += 1.0;
        }
        let norm = out.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm > 0.0 {
            out.iter_mut().for_each(|x| *x /= norm);
        }
        out
    }
}

impl Embedder for Fake {
    fn model(&self) -> &str {
        "fake"
    }

    fn dimensions(&self) -> usize {
        self.dimensions
    }

    fn embed<'a>(
        &'a self,
        texts: &'a [String],
    ) -> BoxFuture<'a, Result<Vec<Vec<f32>>, EmbedError>> {
        Box::pin(async move { Ok(texts.iter().map(|t| self.vector(t)).collect()) })
    }
}
