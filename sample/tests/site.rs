//! The railway's site: its stations' pages (`network-pages`, a page set)
//! beside the API that serves the same rows as JSON.

use zeste::testing::Test;

#[zeste::test(app = sample::app(), seed = "../seed.sql")]
async fn the_stations_pages(t: Test) {
    let client = t.client();
    let list = client.get("/site/stations?status=closed").await.text();
    assert!(
        list.contains(r#"<a href="/site/stations/QUI">Quimper</a>"#),
        "{list}"
    );
    assert!(!list.contains("Rennes"), "{list}");
    let searched = client.get("/site/stations?search=rennes").await.text();
    assert!(searched.contains(">Rennes</a>"), "{searched}");
    let brest = client.get("/site/stations/BRE").await;
    assert!(
        brest.text().contains("<p>Brest: 6 platforms, open.</p>"),
        "{}",
        brest.text()
    );
    assert_eq!(
        client.get("/site/stations/XXX").unchecked().await.status(),
        404
    );
    // The API is still the API's.
    client.get("/stations").await.assert_status(200);
}
