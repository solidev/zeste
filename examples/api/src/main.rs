//! The command line: zeste's commands, a server and a command of the
//! application's own.
//!
//! ```text
//! cargo run -p api -- help
//! cargo run -p api -- migrate
//! cargo run -p api -- import-stations stations.csv
//! cargo run -p api -- serve
//! ```

mod serve;

use api::models::{Region, Station};
use zeste::prelude::*;

// ANCHOR: main
fn main() -> std::process::ExitCode {
    zeste::cli::Cli::new(api::app())
        .command(
            "import-stations",
            "loads stations from a CSV file",
            import_stations,
        )
        .serve(serve::serve)
        .main()
}
// ANCHOR_END: main

/// `import-stations FILE`: a line per station, `code,name,city,region`, the
/// region already there. All of them, or none.
async fn import_stations(cmd: zeste::api::CommandInput) -> zeste::cli::Result {
    let [path] = cmd.args.as_slice() else {
        return Err("usage: import-stations FILE".into());
    };
    let tx = cmd.db()?.begin().await?;
    let mut count = 0;
    for line in std::fs::read_to_string(path)?.lines() {
        let [code, name, city, region] = line.split(',').collect::<Vec<_>>()[..] else {
            return Err(format!("not a station: `{line}`").into());
        };
        let region = tx
            .db()
            .first(&Query::<Region>::new().filter(Region::name().eq(region)))
            .await?
            .ok_or_else(|| format!("no region `{region}`"))?;
        let station = Insert::<Station>::new()
            .value(Station::code(), code)
            .value(Station::name(), name)
            .value(Station::city(), city)
            .value(Station::region_id(), region.id);
        tx.db().insert(&station).await?;
        count += 1;
    }
    tx.commit().await?;
    println!("{count} stations");
    Ok(())
}
