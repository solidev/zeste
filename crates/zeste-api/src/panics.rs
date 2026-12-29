//! A panic in a route the application adds with the framework's own types
//! ([`Api::axum`](crate::app::Api::axum), [`Api::actix`](crate::app::Api::actix))
//! is a 500, logged, as a panic in a resource is ([`crate::call::guarded`]):
//! the frameworks answer nothing to a request whose handler panics, they
//! close its connection.

use crate::call::{Caught, panicked};

/// What the 500 says was being done.
const DOING: &str = "serving a route of the application's";

/// axum: the routes, each request's handler run where a panic is caught.
#[cfg(feature = "axum")]
pub(crate) fn axum_routes(routes: axum::Router<crate::AppState>) -> axum::Router<crate::AppState> {
    routes.layer(axum::middleware::from_fn(
        async |request: axum::extract::Request, next: axum::middleware::Next| match Caught(
            Box::pin(next.run(request)),
        )
        .await
        {
            Ok(response) => response,
            Err(panic) => crate::axum::respond(panicked(DOING, panic.as_ref())),
        },
    ))
}

/// actix-web: the routes in a scope of no prefix, whose middleware catches
/// a panic (a path none of them serves goes on to the application's
/// default service, the pages').
#[cfg(feature = "actix")]
pub(crate) fn actix_routes(
    cfg: &mut actix_web::web::ServiceConfig,
    routes: Vec<crate::app::ActixRoutes>,
) {
    use actix_web::body::MessageBody;
    use actix_web::dev::{ServiceRequest, ServiceResponse};
    use actix_web::middleware::{Next, from_fn};

    /// The request is not kept for the answer (actix routes it by its
    /// only reference): the 500 is an error whose response is zeste's.
    async fn catch(
        request: ServiceRequest,
        next: Next<impl MessageBody + 'static>,
    ) -> Result<ServiceResponse<impl MessageBody>, actix_web::Error> {
        match Caught(Box::pin(next.call(request))).await {
            Ok(response) => response,
            Err(panic) => {
                let answer = crate::actix::respond(panicked(DOING, panic.as_ref()));
                let why = "a panic in a route of the application's";
                Err(actix_web::error::InternalError::from_response(why, answer).into())
            }
        }
    }

    cfg.service(
        actix_web::web::scope("")
            .wrap(from_fn(catch))
            .configure(move |scope| {
                for routes in &routes {
                    routes(scope);
                }
            }),
    );
}
