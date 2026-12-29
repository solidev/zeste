//! Each example of the chapters on queries, between `ANCHOR` comments the
//! book includes, run against the sample's database: its SQL and what it
//! read are written to `out/`.

mod aggregates;
mod answers;
mod arrays;
mod conditions;
mod ctes;
mod dates;
mod expressions;
mod first_query;
mod grants;
mod lab;
mod loading;
mod lookups;
mod many;
mod models;
mod ordering;
mod pagination;
mod raw;
mod relations;
mod running;
mod selecting;
mod show;
mod subqueries;
mod transactions;
mod trees;
mod writing;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("DATABASE_URL")?;
    let db = zeste::db::Db::connect(&url)?;
    first_query::all(&db).await?;
    running::all(&db).await?;
    selecting::all(&db).await?;
    conditions::all(&db).await?;
    lookups::all(&db).await?;
    relations::all(&db).await?;
    ordering::all(&db).await?;
    pagination::all(&db).await?;
    expressions::all(&db).await?;
    dates::all(&db).await?;
    aggregates::all(&db).await?;
    subqueries::all(&db).await?;
    loading::all(&db).await?;
    writing::all(&db).await?;
    many::all(&db).await?;
    trees::all(&db).await?;
    ctes::all(&db).await?;
    transactions::all(&db).await?;
    raw::all(&db).await?;
    models::all(&db).await?;
    arrays::all(&db).await?;
    answers::all(&db).await?;
    grants::all(&db).await?;
    Ok(())
}
