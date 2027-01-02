//! [`ClientAddress`]: the client's address in a route written with the web
//! framework's own types ([`Api::axum`](crate::Api::axum),
//! [`Api::actix`](crate::Api::actix)), through the trusted proxies, as
//! [`AppState::client_address`] gives it in the rest of an application.

use std::net::{IpAddr, SocketAddr};

use crate::{AppState, Request};

/// The client's address, an argument of an axum or actix-web handler:
/// the peer's, or the one a proxy the application trusts forwards
/// ([`Application::trusted_proxies`](crate::Application::trusted_proxies)).
///
/// ```ignore
/// # // from: crates/zeste/tests/own_routes.rs#address
/// async fn who(ClientAddress(address): ClientAddress) -> String {
///     address.map_or("unknown".to_owned(), |ip| ip.to_string())
/// }
/// ```
///
/// `None` when the server does not know its peer: a test's request
/// without `.peer(..)`, an axum server of your own started without
/// `into_make_service_with_connect_info`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientAddress(pub Option<IpAddr>);

impl ClientAddress {
    /// From what the framework has: the peer, and the values of
    /// `X-Forwarded-For`.
    fn of<'a>(
        state: &AppState,
        peer: Option<SocketAddr>,
        forwarded: impl Iterator<Item = &'a [u8]>,
    ) -> ClientAddress {
        let headers = forwarded
            .map(|value| String::from_utf8_lossy(value).into_owned())
            .map(|value| ("x-forwarded-for".to_owned(), value))
            .collect();
        ClientAddress(state.client_address(&Request {
            peer,
            headers,
            ..Request::default()
        }))
    }
}

#[cfg(feature = "axum")]
impl<S> axum::extract::FromRequestParts<S> for ClientAddress
where
    S: Send + Sync,
    AppState: axum::extract::FromRef<S>,
{
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &S,
    ) -> Result<ClientAddress, Self::Rejection> {
        use axum::extract::{ConnectInfo, FromRef};
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>();
        let forwarded = parts.headers.get_all("x-forwarded-for").iter();
        Ok(ClientAddress::of(
            &AppState::from_ref(state),
            peer.map(|info| info.0),
            forwarded.map(|value| value.as_bytes()),
        ))
    }
}

#[cfg(feature = "actix")]
impl actix_web::FromRequest for ClientAddress {
    type Error = actix_web::Error;
    type Future = std::future::Ready<Result<ClientAddress, actix_web::Error>>;

    fn from_request(
        request: &actix_web::HttpRequest,
        _: &mut actix_web::dev::Payload,
    ) -> Self::Future {
        let Some(state) = request.app_data::<actix_web::web::Data<AppState>>() else {
            let why = "ClientAddress: the `App` holds no `web::Data<AppState>`";
            return std::future::ready(Err(actix_web::error::ErrorInternalServerError(why)));
        };
        let forwarded = request.headers().get_all("x-forwarded-for");
        std::future::ready(Ok(ClientAddress::of(
            state,
            request.peer_addr(),
            forwarded.map(|value| value.as_bytes()),
        )))
    }
}
