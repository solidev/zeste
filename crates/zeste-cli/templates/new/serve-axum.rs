//! The server: what `serve` runs. Middleware, logging and the shutdown
//! are written here; the application's CORS comes with its routes.

pub async fn serve(app: &zeste::Application, settings: zeste::cli::Serve) -> std::io::Result<()> {
    let router = app.router(app.state_with(settings.databases));
    let listener = tokio::net::TcpListener::bind(&settings.bind).await?;
    println!("{} listening on http://{}", app.title(), settings.bind);
    // With the client's address, which the requests (and the audit log) read.
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
}
