//! The server, written here (`examples/hello` leaves it to zeste): an
//! actix-web application, with its middleware, that serves zeste's routes.

use std::sync::Arc;

use actix_web::{App, HttpServer, middleware, web};

/// What the command `serve` runs.
pub async fn serve(app: &zeste::Application, settings: zeste::cli::Serve) -> std::io::Result<()> {
    let state = app.state_with(settings.databases);
    let app = Arc::new(app.clone());
    println!("{} listening on http://{}", app.title(), settings.bind);
    HttpServer::new(move || {
        let app = app.clone();
        // ANCHOR: actix
        App::new()
            .app_data(web::Data::new(state.clone()))
            .wrap(app.actix_cors())
            .wrap(middleware::Compress::default())
            .configure(|cfg| app.configure(cfg))
        // ANCHOR_END: actix
    })
    .bind(&settings.bind)?
    .run()
    .await
}
