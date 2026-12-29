//! queries/trees.md

use network_models::{Region, Station};
use zeste::db::Db;
use zeste::prelude::*;

use crate::show;

/// The keys of the regions a walk gives, in order.
macro_rules! keys {
    ($db:expr, $walk:expr) => {{
        let q = Query::<Region>::new()
            .filter(Region::id().in_sub($walk))
            .select(Region::id())
            .order_by([Region::id().asc()]);
        let ids = $db.rows(&q).await?;
        ids.into_iter().map(|(id,)| id).collect::<Vec<_>>()
    }};
}

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: subtree
    // The stations of Bretagne, or of any region inside it.
    let breton = Query::<Station>::new().filter(Station::region_id().in_sub(Region::subtree(2)));
    // ANCHOR_END: subtree
    show::cond("trees-subtree", breton.to_sql());
    let ids = db
        .rows(&breton.select(Station::id()).order_by([Station::id().asc()]))
        .await?;
    show::value(
        "trees-subtree",
        ids.into_iter().map(|(id,)| id).collect::<Vec<_>>(),
    );

    let mut table = String::new();
    macro_rules! row {
        ($text:literal, $walk:expr) => {
            table.push_str(&format!("| `{}` | {:?} |\n", $text, keys!(db, $walk)));
        };
    }
    row!("Region::subtree(1)", Region::subtree(1));
    row!(
        "Region::subtree(1).without_self()",
        Region::subtree(1).without_self()
    );
    row!(
        "Region::subtree(2).include_self(false)",
        Region::subtree(2).include_self(false)
    );
    row!(
        "Region::subtree(1).max_down(1)",
        Region::subtree(1).max_down(1)
    );
    row!(
        "Region::subtree(vec![1, 5]).down_to_level(1)",
        Region::subtree(vec![1, 5]).down_to_level(1)
    );
    row!(
        "Region::subtree(vec![1, 5]).at_level(1)",
        Region::subtree(vec![1, 5]).at_level(1)
    );
    row!(
        "Region::subtree(vec![1, 5]).at_level(2)",
        Region::subtree(vec![1, 5]).at_level(2)
    );
    row!(
        "Region::subtree(1).stop_at(Region::name().eq(\"Bretagne\"))",
        Region::subtree(1).stop_at(Region::name().eq("Bretagne"))
    );
    show::text("trees-subtree-options", &table);

    let mut table = String::new();
    macro_rules! row {
        ($text:literal, $walk:expr) => {
            table.push_str(&format!("| `{}` | {:?} |\n", $text, keys!(db, $walk)));
        };
    }
    row!("Region::ancestry(3)", Region::ancestry(3));
    row!(
        "Region::ancestry(3).without_self()",
        Region::ancestry(3).without_self()
    );
    row!(
        "Region::ancestry(3).max_up(1)",
        Region::ancestry(3).max_up(1)
    );
    row!(
        "Region::ancestry(3).up_to_level(1)",
        Region::ancestry(3).up_to_level(1)
    );
    row!(
        "Region::ancestry(3).at_level(1)",
        Region::ancestry(3).at_level(1)
    );
    row!(
        "Region::subtree(Region::ancestry(3).at_level(1))",
        Region::subtree(Region::ancestry(3).at_level(1))
    );
    row!(
        "Region::ancestry_where(Region::name().eq(\"Finistère\"))",
        Region::ancestry_where(Region::name().eq("Finistère"))
    );
    show::text("trees-ancestry-options", &table);

    // ANCHOR: subtree-where
    // The stations whose region, or one of the regions above it, is called "Bretagne".
    let breton = Query::<Station>::new()
        .filter(Station::region_id().in_sub(Region::subtree_where(Region::name().eq("Bretagne"))));
    // ANCHOR_END: subtree-where
    let ids = db
        .rows(&breton.select(Station::id()).order_by([Station::id().asc()]))
        .await?;
    show::value(
        "trees-subtree-where",
        ids.into_iter().map(|(id,)| id).collect::<Vec<_>>(),
    );

    // ANCHOR: with-start
    let pairs = db.rows(&Region::ancestry(vec![3, 4]).with_start()).await?; // a Vec<(RegionId, RegionId)>
    // ANCHOR_END: with-start
    show::value("trees-with-start", pairs);
    // ANCHOR: carriers
    // France and Bretagne each carry a value: which one does each region take?
    let carriers = || Region::name().in_(["France", "Bretagne"]);
    let pairs = db
        .rows(
            &Region::subtree_where(carriers())
                .stop_at(carriers())
                .with_start(),
        )
        .await?;
    // ANCHOR_END: carriers
    show::value("trees-carriers", pairs);

    // ANCHOR: paths
    let paths = Region::paths(db, vec![3, 4, 5, 99], Region::name()).await?;
    // ANCHOR_END: paths
    let sorted: std::collections::BTreeMap<_, _> = paths.into_iter().collect();
    show::value("trees-paths", sorted);

    // ANCHOR: tree
    let tree = Region::tree_by_text(Region::name().expr());
    let query = Query::<Region>::new()
        .with_tree(&tree)
        .select((Region::id(), tree.depth(), tree.path()))
        .order_by([tree.asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: tree
    show::sql("trees-tree", query.to_sql());
    show::value("trees-tree", rows);
    // ANCHOR: tree-filter
    let tree = Region::tree(Region::id().expr());
    let query = Query::<Region>::new()
        .with_tree(&tree)
        .filter(tree.depth().ge(1))
        .select((Region::name(), tree.depth(), tree.key()))
        .order_by([tree.asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: tree-filter
    show::value("trees-tree-filter", rows);

    // ANCHOR: descendants
    let below = Region::descendants(2); // a Cte<Descent<Region>>
    let stations = Query::<Station>::new()
        .with(&below)
        .join_cte(&below.r(), Station::region_id().eq(below.c().key()));
    // ANCHOR_END: descendants
    show::sql("trees-descendants", stations.to_sql());
    let ids = db
        .rows(
            &stations
                .select(Station::id())
                .order_by([Station::id().asc()]),
        )
        .await?;
    show::value(
        "trees-descendants",
        ids.into_iter().map(|(id,)| id).collect::<Vec<_>>(),
    );
    // ANCHOR: descendants-rows
    let rows = db.rows(&below.rows()).await?; // a Vec<Descent<Region>>
    // ANCHOR_END: descendants-rows
    let mut text = String::new();
    for row in &rows {
        text.push_str(&format!("{row:?}\n"));
    }
    show::text("trees-descendants-rows", &text);
    // ANCHOR: descendants-of
    let down = Region::descendants_of(vec![1, 2, 5]);
    let query = Query::<Region>::new()
        .with(&down)
        .filter(Region::id().in_([1, 2, 5]))
        .select((
            Region::id(),
            Query::<Station>::new()
                .join_cte(&down.r(), Station::region_id().eq(down.c().key()))
                .filter(down.c().start().eq(Region::id().outer()))
                .scalar_count(),
        ))
        .order_by([Region::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: descendants-of
    show::value("trees-descendants-of", rows);
    Ok(())
}
