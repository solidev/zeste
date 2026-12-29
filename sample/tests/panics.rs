//! A panic while a request is served: in a resource's action, in a hook
//! around the resources, in a plugin's route, in a route the application
//! adds with the framework's own types (`Api::axum`, `Api::actix`). Each is a 500 for that
//! request, and the server answers the next one. On real servers, over
//! TCP: what a framework does with a panic cannot be seen through its
//! test helpers, which let it through. No database: nothing here reads one.

#![cfg(any(feature = "axum", feature = "actix"))]

use zeste::api::plugin::{Plugin, Route, Setup};
use zeste::api::{Answer, Api, Around, Call, Ctx, Next};
use zeste::prelude::*;
use zeste::{Application, Resource, Serializer, actions};

#[derive(Debug, Clone, Model)]
#[model(table = "t_probe")]
pub struct Probe {
    pub id: i64,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Probe)]
pub struct ProbeOut {
    pub id: Option<i64>,
}

#[derive(Resource)]
#[resource(model = Probe, path = "probes", out = ProbeOut, actions)]
#[rule(anyone)]
pub struct ProbeResource;

#[actions]
impl ProbeResource {
    /// Answers.
    #[action(GET)]
    pub async fn fine(_ctx: &Ctx) -> Result<i64, zeste::api::ApiError> {
        Ok(1)
    }

    /// Panics, as a bug of the application would.
    #[action(GET)]
    pub async fn boom(_ctx: &Ctx) -> Result<i64, zeste::api::ApiError> {
        panic!("the action's bug")
    }
}

/// A hook that panics when asked to, and a route that always does.
struct Faulty;

impl Around for Faulty {
    fn around<'a>(
        &'a self,
        call: &'a Call<'a>,
        next: Next<'a>,
    ) -> std::pin::Pin<Box<dyn Future<Output = Answer> + Send + 'a>> {
        Box::pin(async move {
            assert!(call.header("x-boom").is_none(), "the hook's bug");
            next.run(call).await
        })
    }
}

impl Plugin for Faulty {
    fn install(self, setup: &mut Setup<'_>) {
        setup.around(Faulty);
        setup.route(Route::get("/boom-route", |_| async {
            panic!("the route's bug")
        }));
    }
}

/// The route of the application's own, with the framework's types.
async fn own_route() -> &'static str {
    panic!("the own route's bug")
}

fn app() -> Application {
    let api = Api::new("probes").resource::<ProbeResource>();
    #[cfg(feature = "axum")]
    let api = api.axum(|| axum::Router::new().route("/boom-own", axum::routing::get(own_route)));
    #[cfg(feature = "actix")]
    let api = api.actix(|cfg| {
        cfg.route("/boom-own", actix_web::web::get().to(own_route));
    });
    Application::new("Panics", "1").api(api).with(Faulty)
}

/// A database that is never reached: the pool connects on first use.
fn db() -> Db {
    Db::connect("postgres://nobody@127.0.0.1:1/none").unwrap()
}

/// What a client sees of one request: its status and body, or that the
/// connection gave no answer.
async fn get(base: &str, path: &str, boom: bool) -> Result<(u16, String), String> {
    let mut request = reqwest::Client::new().get(format!("{base}{path}"));
    if boom {
        request = request.header("x-boom", "1");
    }
    let response = request.send().await.map_err(|e| format!("{e:?}"))?;
    let status = response.status().as_u16();
    Ok((status, response.text().await.map_err(|e| format!("{e:?}"))?))
}

/// The three panics, each followed by a request that must be answered.
async fn panics_are_answers(base: &str) {
    const INTERNAL: &str = r#"{"detail":"Internal server error."}"#;
    assert_eq!(
        get(base, "/probes/fine", false).await,
        Ok((200, "1".to_owned()))
    );
    for (path, boom) in [
        ("/probes/boom", false),
        ("/probes/fine", true),
        ("/boom-route", false),
        ("/boom-own", false),
    ] {
        assert_eq!(
            get(base, path, boom).await,
            Ok((500, INTERNAL.to_owned())),
            "{path}"
        );
        assert_eq!(
            get(base, "/probes/fine", false).await,
            Ok((200, "1".to_owned())),
            "after {path}"
        );
    }
}

#[cfg(feature = "axum")]
#[tokio::test]
async fn axum_answers_500_and_goes_on() {
    let app = app();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let router = app.router(app.state(db()));
    tokio::spawn(async move { axum::serve(listener, router).await });
    panics_are_answers(&base).await;
}

#[cfg(feature = "actix")]
#[actix_web::test]
async fn actix_answers_500_and_goes_on() {
    use actix_web::{App, HttpServer, web};

    let app = app();
    let state = app.state(db());
    // One worker: the next request is answered by the one that panicked.
    let server = HttpServer::new(move || {
        let app = app.clone();
        App::new()
            .app_data(web::Data::new(state.clone()))
            .configure(move |cfg| app.configure(cfg))
    })
    .workers(1)
    .bind(("127.0.0.1", 0))
    .unwrap();
    let base = format!("http://{}", server.addrs()[0]);
    actix_web::rt::spawn(server.run());
    panics_are_answers(&base).await;
}
