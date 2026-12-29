//! A body sent as it is made ([`Answer::streamed`](super::Answer::streamed)):
//! its pieces, taken once by whoever sends them.

use std::fmt;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};

pub use bytes::Bytes;

/// The pieces of a body, in order, as they come. An error ends the body:
/// what was sent before it stays sent.
pub type Pieces = Pin<Box<dyn futures_core::Stream<Item = Result<Bytes, std::io::Error>> + Send>>;

/// A streamed body. It is sent once: by the adapter (axum, actix-web), or
/// read by the test client. A clone of its answer shares it, and the first
/// to [`take`](Stream::take) it has it.
#[derive(Clone)]
pub struct Stream(Arc<Mutex<Option<Pieces>>>);

impl Stream {
    /// `pieces`, to be sent.
    pub fn new(
        pieces: impl futures_core::Stream<Item = Result<Bytes, std::io::Error>> + Send + 'static,
    ) -> Stream {
        use futures_util::StreamExt as _;
        // The client sees a body cut short, and nothing else: the log says why.
        let logged = pieces.inspect(|piece| {
            if let Err(error) = piece {
                tracing::error!(target: "zeste::request", "a streamed body cut short: {error}");
            }
        });
        Stream(Arc::new(Mutex::new(Some(Box::pin(logged)))))
    }

    /// The pieces, to send; `None` once taken.
    pub fn take(&self) -> Option<Pieces> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// A request's body as it comes, for an action that reads it so
/// ([`Uploads`](crate::uploads::Uploads)): set by the adapters instead of
/// reading it, taken once by the pipeline.
#[derive(Clone)]
pub struct BodyStream(Arc<Mutex<Option<Pieces>>>);

impl BodyStream {
    /// `pieces`, as the client sends them.
    pub fn new(
        pieces: impl futures_core::Stream<Item = Result<Bytes, std::io::Error>> + Send + 'static,
    ) -> BodyStream {
        BodyStream(Arc::new(Mutex::new(Some(Box::pin(pieces)))))
    }

    /// The pieces, to read; `None` once taken.
    pub fn take(&self) -> Option<Pieces> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

impl fmt::Debug for BodyStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BodyStream(..)")
    }
}

/// A streamed body read whole ([`Stream::read`]): what a test looks at.
#[derive(Debug, Default)]
pub struct Read {
    /// The pieces, in the order they came.
    pub pieces: Vec<Bytes>,
    /// The error that cut the body short, if one did.
    pub error: Option<std::io::Error>,
}

impl Stream {
    /// Every piece, until the end or an error: for tests, which look at the
    /// whole body. Empty once taken.
    pub async fn read(&self) -> Read {
        use futures_util::StreamExt as _;
        let mut read = Read::default();
        let Some(mut pieces) = self.take() else {
            return read;
        };
        while let Some(piece) = pieces.next().await {
            match piece {
                Ok(bytes) => read.pieces.push(bytes),
                Err(error) => {
                    read.error = Some(error);
                    break;
                }
            }
        }
        read
    }
}

impl fmt::Debug for Stream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Stream(..)")
    }
}
