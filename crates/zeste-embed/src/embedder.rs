//! The [`Embedder`] trait, its error, and the one `ZESTE_EMBED_URL` names.

use std::sync::Arc;

use zeste::api::BoxFuture;

/// What makes vectors of texts: a server, or a model in the process.
pub trait Embedder: Send + Sync + 'static {
    /// The model's name (`bge-m3`), stored beside each vector.
    fn model(&self) -> &str;

    /// The length of its vectors.
    fn dimensions(&self) -> usize;

    /// The vectors of `texts`, in their order.
    fn embed<'a>(&'a self, texts: &'a [String])
    -> BoxFuture<'a, Result<Vec<Vec<f32>>, EmbedError>>;
}

/// Why texts were not embedded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmbedError {
    /// The server could not be reached, or answered an error: another
    /// attempt may succeed.
    Unavailable(String),
    /// It answered what is not vectors of the right size.
    Answer(String),
}

impl std::fmt::Display for EmbedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EmbedError::Unavailable(e) => write!(f, "the embedding server: {e}"),
            EmbedError::Answer(e) => write!(f, "the embedding server's answer: {e}"),
        }
    }
}

impl std::error::Error for EmbedError {}

/// The embedder `ZESTE_EMBED_URL` names, and its `batch`.
pub(super) fn from_url(
    url: &str,
    key: Option<String>,
) -> Result<(Arc<dyn Embedder>, Option<usize>), String> {
    let (target, query) = url.split_once('?').unwrap_or((url, ""));
    let mut options = Options::default();
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        let number = || {
            value
                .parse::<usize>()
                .map_err(|_| format!("ZESTE_EMBED_URL: {name}={value} is not a number"))
        };
        match name {
            "model" => options.model = Some(value.to_owned()),
            "dimensions" => options.dimensions = Some(number()?),
            "batch" => options.batch = Some(number()?),
            _ => {
                return Err(format!(
                    "ZESTE_EMBED_URL: …?{pair}: expected model, dimensions or batch"
                ));
            }
        }
    }
    let dimensions = options
        .dimensions
        .ok_or("ZESTE_EMBED_URL: …?dimensions=n is required (the length of its vectors)")?;
    if target == "fake:" {
        return Ok((Arc::new(super::Fake::new(dimensions)), options.batch));
    }
    let base = match target.split_once("://") {
        Some(("openai", rest)) => format!("https://{rest}"),
        Some(("openai+http", rest)) => format!("http://{rest}"),
        _ => {
            return Err(format!(
                "ZESTE_EMBED_URL={url}: expected openai://…, openai+http://… or fake:"
            ));
        }
    };
    let model = options
        .model
        .ok_or("ZESTE_EMBED_URL: …?model=name is required")?;
    #[cfg(feature = "openai")]
    {
        let embedder = super::openai::OpenAi::new(&base, &model, dimensions, key);
        Ok((Arc::new(embedder), options.batch))
    }
    #[cfg(not(feature = "openai"))]
    {
        let _ = (base, model, key);
        Err("ZESTE_EMBED_URL=openai://…: zeste is built without embed-openai".to_owned())
    }
}

/// `?model=…&dimensions=…&batch=…`.
#[derive(Default)]
struct Options {
    model: Option<String>,
    dimensions: Option<usize>,
    batch: Option<usize>,
}
