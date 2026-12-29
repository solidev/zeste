//! The server: what `serve` runs. Middleware, logging and the shutdown
//! are written here; the application's CORS comes with its routes.

use actix_web::{App, HttpServer, web};

pub async fn serve(app: &zeste::Application, settings: zeste::cli::Serve) -> std::io::Result<()> {
    let state = app.state_with(settings.databases);
    let app = std::sync::Arc::new(app.clone());
    println!("{} listening on http://{}", app.title(), settings.bind);
    HttpServer::new(move || {
        let app = app.clone();
        App::new()
            // The application's CORS (`zeste::api::cors`), if it has one.
            .wrap(app.actix_cors())
            .app_data(web::Data::new(state.clone()))
            .configure(move |cfg| app.configure(cfg))
    })
    .bind(&settings.bind)?
    .run()
    .await
}
