//! The routes an application adds with axum's own types
//! ([`Api::axum`](crate::Api::axum)), for the dispatcher: a request zeste's
//! own routing does not serve goes through the application's whole router,
//! as on a server (its fallback, its CORS).

use std::sync::{Arc, OnceLock};

use axum::body::{Body, HttpBody as _};
use axum::extract::ConnectInfo;
use tower::ServiceExt as _;

use crate::call::{Answer, Request};
use crate::{AppState, Application};

/// The application's router, built at the first request it serves.
#[derive(Clone)]
pub(super) struct Own {
    app: Application,
    router: Arc<OnceLock<axum::Router<AppState>>>,
}

impl Own {
    /// `None` when the application has no route of its own.
    pub(super) fn of(app: &Application) -> Option<Own> {
        app.has_own_axum().then(|| Own {
            app: app.clone(),
            router: Arc::default(),
        })
    }

    pub(super) async fn serve(&self, state: &AppState, request: Request) -> Answer {
        let request = match to_axum(request) {
            Ok(request) => request,
            Err(why) => {
                let mut answer = Answer::new(400);
                answer.body = why.into_bytes();
                return answer;
            }
        };
        let router = self.router.get_or_init(|| self.app.whole_router());
        match router
            .clone()
            .with_state(state.clone())
            .oneshot(request)
            .await
        {
            Ok(response) => answer_of(response).await,
            Err(never) => match never {},
        }
    }
}

/// The request as axum has it; why it cannot be one otherwise (a path
/// that is not written as a URL is).
fn to_axum(request: Request) -> Result<axum::extract::Request, String> {
    let url = match request.query.is_empty() {
        true => request.path,
        false => format!("{}?{}", request.path, request.query),
    };
    let mut out = axum::http::Request::builder()
        .method(request.method.as_str())
        .uri(&url);
    for (name, value) in &request.headers {
        out = out.header(name, value);
    }
    let mut out = out
        .body(Body::from(request.body))
        .map_err(|error| format!("{} {url} is not a request: {error}", request.method))?;
    if let Some(peer) = request.peer {
        out.extensions_mut().insert(ConnectInfo(peer));
    }
    Ok(out)
}

/// axum's response as zeste's: a body of a known length whole, another
/// streamed.
async fn answer_of(response: axum::response::Response) -> Answer {
    use futures_util::TryStreamExt as _;
    let (parts, body) = response.into_parts();
    let mut answer = Answer::new(parts.status.as_u16());
    answer.headers = parts
        .headers
        .iter()
        .map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            (name.as_str().to_owned(), value)
        })
        .collect();
    if body.size_hint().exact().is_none() {
        let pieces = body.into_data_stream().map_err(std::io::Error::other);
        answer.stream = Some(crate::call::Stream::new(pieces));
        return answer;
    }
    match axum::body::to_bytes(body, usize::MAX).await {
        Ok(body) => answer.body = body.to_vec(),
        Err(error) => {
            tracing::error!(%error, "the body of an axum route's answer");
            return Answer::new(500);
        }
    }
    answer
}
