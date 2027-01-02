//! queries/lookups.md

use network_models::Station;
use zeste::db::Db;
use zeste::prelude::*;

use crate::lab::{Product, ProductId, Provider};
use crate::show;

macro_rules! stations {
    ($db:expr, $name:expr, $cond:expr) => {{
        let q = Query::<Station>::new().filter($cond);
        show::cond($name, q.to_sql());
        let ids = $db
            .rows(&q.select(Station::id()).order_by([Station::id().asc()]))
            .await?;
        show::value($name, ids.into_iter().map(|(id,)| id).collect::<Vec<_>>());
    }};
}

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: iexact
    let rennes = Station::name().iexact("rennes");
    // ANCHOR_END: iexact
    stations!(db, "lookups-iexact", rennes);
    // ANCHOR: icontains
    let mat = Station::name().icontains("mat");
    // ANCHOR_END: icontains
    stations!(db, "lookups-icontains", mat);
    // ANCHOR: istartswith
    let par = Station::name().istartswith("par");
    // ANCHOR_END: istartswith
    stations!(db, "lookups-istartswith", par);
    // ANCHOR: sensitive
    let tou = Station::name().startswith("Tou"); // "tou" would keep none
    let centrale = Station::name().endswith("Centrale");
    let ar = Station::name().contains("ar");
    // ANCHOR_END: sensitive
    stations!(db, "lookups-startswith", tou);
    stations!(db, "lookups-endswith", centrale);
    stations!(db, "lookups-text-contains", ar);
    // ANCHOR: iendswith
    let nasse = Station::name().iendswith("NASSE");
    // ANCHOR_END: iendswith
    stations!(db, "lookups-iendswith", nasse);
    // ANCHOR: similarity
    let alike = || Station::name().similarity("Ren");
    let closest = Query::<Station>::new()
        .filter(alike().gt(0.2))
        .order_by([alike().desc()])
        .select((Station::name(), alike()));
    // ANCHOR_END: similarity
    show::sql("lookups-similarity", closest.to_sql());
    show::rows("lookups-similarity", db.rows(&closest).await?);
    // ANCHOR: similar-to
    let near = Station::name().similar_to("Ren", 0.2);
    // ANCHOR_END: similar-to
    stations!(db, "lookups-similar-to", near);
    // ANCHOR: like
    let paris = Station::name().like("Paris %");
    let centrale = Station::name().ilike("%CENTRALE");
    // ANCHOR_END: like
    stations!(db, "lookups-like", paris);
    stations!(db, "lookups-ilike", centrale);
    // ANCHOR: escape
    use zeste::query::like_escape;

    let fifty = Station::name().like(format!("%{}%", like_escape("50%")));
    // ANCHOR_END: escape
    stations!(db, "lookups-escape", fifty);
    // ANCHOR: unaccent
    let quimper = Station::city().unaccent().icontains("quimper");
    // ANCHOR_END: unaccent
    stations!(db, "lookups-unaccent", quimper);
    // ANCHOR: upper
    let brest = Station::city().upper().eq("BREST");
    // ANCHOR_END: upper
    stations!(db, "lookups-upper", brest);
    // ANCHOR: regex
    let three_letters = Station::code()
        .expr()
        .wrap::<bool>("{} ~ '^[A-Z]{3}$'")
        .eq(true);
    // ANCHOR_END: regex
    stations!(db, "lookups-regex", three_letters);

    // ANCHOR: contains
    let both = Station::services().contains(["wifi", "lift"]); // every one of them
    let either = Station::services().overlaps(["bikes", "lift"]); // at least one
    // ANCHOR_END: contains
    stations!(db, "lookups-contains", both);
    stations!(db, "lookups-overlaps", either);
    // ANCHOR: empty-array
    let none = Station::services().eq(Vec::<String>::new());
    // ANCHOR_END: empty-array
    stations!(db, "lookups-empty-array", none);
    // ANCHOR: as-text
    let bikes = Station::services().as_text().icontains("bik");
    // ANCHOR_END: as-text
    stations!(db, "lookups-as-text", bikes);

    // ANCHOR: int-array
    let sized = Product::sizes().contains([42]);
    // ANCHOR_END: int-array
    show::cond(
        "lookups-int-array",
        Query::<Product>::new().filter(sized).to_sql(),
    );

    // ANCHOR: json
    let coloured = Product::extra().has_key("colour"); // the key is there
    let some = Product::extra().has_any_key(["colour", "weight"]); // at least one is
    let red = Product::extra().json_text("colour").eq("red"); // the text at a key
    // ANCHOR_END: json
    show::cond(
        "lookups-json-key",
        Query::<Product>::new().filter(coloured).to_sql(),
    );
    show::cond(
        "lookups-json-any",
        Query::<Product>::new().filter(some).to_sql(),
    );
    show::cond(
        "lookups-json-text",
        Query::<Product>::new().filter(red).to_sql(),
    );

    // ANCHOR: json-typed
    let stats = Provider::stats();
    let busy = stats.billitems_6m().gt(100); // a number, cast as one
    let sold = stats.products().contains([ProductId::new(42)]); // a list of keys
    let some = stats
        .products()
        .overlaps([ProductId::new(1), ProductId::new(2)]);
    let fresh = stats.gammes().get("1G").ge(1000); // a map's value, by key
    // ANCHOR_END: json-typed
    let providers = |cond| Query::<Provider>::new().filter(cond).to_sql();
    show::cond("lookups-json-number", providers(busy));
    show::cond("lookups-json-list", providers(sold));
    show::cond("lookups-json-overlaps", providers(some));
    show::cond("lookups-json-map", providers(fresh));
    Ok(())
}
