//! Signing a client in and out through `zeste_auth`'s routes
//! ([`Client::sign_in`], [`Client::logout`]), as a client of the API does:
//! the tokens it is answered are kept in the [`Client`] it gives.

use std::future::Future;

use super::{Client, Response};

impl Client {
    /// Signs in through `zeste_auth`'s `POST /auth/token` (wherever the
    /// application put it: `Auth::prefix`, its trailing slash) and keeps
    /// the access token, and the refresh token for [`Client::logout`]:
    /// what a client of the API does. Fails the test when the sign-in is
    /// refused.
    #[track_caller]
    pub fn sign_in(
        &self,
        username: &str,
        password: &str,
    ) -> impl Future<Output = Client> + Send + 'static {
        let path = self.sign_in_routes().map_or_else(
            || self.app.slash().apply("/auth/token"),
            |routes| routes.token,
        );
        self.sign_in_at(&path, username, password)
    }

    /// The same, at another path.
    #[track_caller]
    pub fn sign_in_at(
        &self,
        path: &str,
        username: &str,
        password: &str,
    ) -> impl Future<Output = Client> + Send + 'static + use<> {
        let request = self
            .anonymous()
            .post(path)
            .json(&serde_json::json!({"username": username, "password": password}));
        let client = self.clone();
        let username = username.to_owned();
        async move {
            let answer = request.send().await;
            let Some(access) = answer.json()["access"].as_str().map(str::to_owned) else {
                panic!(
                    "signing in as {username} was refused: {} {}",
                    answer.status(),
                    answer.text()
                );
            };
            Client {
                refresh: answer.json()["refresh"].as_str().map(str::to_owned),
                ..client.token(&access)
            }
        }
    }

    /// Signs out through `zeste_auth`'s `POST /auth/logout`, with the
    /// refresh token [`Client::sign_in`] kept: the answer. The access
    /// token still signs in until it expires, as simplejwt's does. Fails
    /// the test when the client did not sign in, or the application has no
    /// such route (`Auth::without_logout`).
    #[track_caller]
    pub fn logout(&self) -> impl Future<Output = Response> + Send + 'static {
        let Some(refresh) = self.refresh.clone() else {
            panic!("logout: this client did not sign in (`sign_in`)");
        };
        let Some(path) = self.sign_in_routes().and_then(|routes| routes.logout) else {
            panic!("logout: the application has no sign-out route (zeste_auth's `/auth/logout`)");
        };
        self.anonymous()
            .post(&path)
            .json(&serde_json::json!({ "refresh": refresh }))
            .send()
    }

    /// The paths of the sign-in plugin, in the application's form.
    fn sign_in_routes(&self) -> Option<zeste_api::SignInRoutes> {
        let routes = self.state.services.get::<zeste_api::SignInRoutes>()?;
        let slash = self.app.slash();
        Some(zeste_api::SignInRoutes {
            token: slash.apply(&routes.token),
            logout: routes.logout.as_deref().map(|path| slash.apply(path)),
        })
    }
}
