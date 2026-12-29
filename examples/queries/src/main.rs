//! The command line: zeste's, and a command that prints a query's rows.
//!
//! ```text
//! cargo run -p queries -- migrate
//! psql "$DATABASE_URL" -f examples/queries/seed.sql
//! cargo run -p queries -- stations
//! ```

fn main() -> std::process::ExitCode {
    zeste::cli::Cli::new(queries::app())
        .command("stations", "the stations, and what leaves them", stations)
        .main()
}

async fn stations(cmd: zeste::api::CommandInput) -> zeste::cli::Result {
    for station in queries::rows::sheets(&cmd.db()?).await? {
        println!(
            "{} ({}): {} departures",
            station.code, station.region, station.departures
        );
    }
    Ok(())
}
